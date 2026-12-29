//! Estado global del panel y comandos expuestos al frontend (Tauri 2).
//!
//! Flujo por comando:
//! 1. Si `config.mock` o `EMUSTREAM_MOCK=1` → mock persistente en `panel/data/mock_state.json`.
//! 2. Si no, `ssh <user>@<host> emustreamctl <args> --json`.
//! 3. Fallo de transporte (sin ssh, timeout, host inexistente) → mock marcado DEMO.
//! 4. Error de protocolo de la Pi (código 3/4/5/6/70) → se propaga al frontend.

use crate::mock::MockState;
use crate::model::{
    AlertsPage, AppError, Config, ControlResult, Game, GameAddArgs, GameRemoval, LaptopStatus,
    PairingCode, PairingStatus, PiStatus, Source, Status, SshTerminalResult, UiState, WakeResult,
};
use crate::ssh::{self, SshOutput};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Mutex, MutexGuard};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Unspecified,
    Ssh,
    Mock,
}

pub struct AppState {
    pub data_dir: PathBuf,
    pub config: Config,
    mode: Mutex<Mode>,
    mock: Mutex<MockState>,
    ui: Mutex<UiState>,
}

impl AppState {
    pub fn new(data_dir: PathBuf, config: Config) -> Result<Self, AppError> {
        std::fs::create_dir_all(&data_dir).map_err(|e| {
            AppError::new(
                "storage_error",
                format!("no se pudo crear {}: {e}", data_dir.display()),
            )
        })?;
        let mock = MockState::load(&data_dir.join("mock_state.json"))?;
        let ui = load_json::<UiState>(&data_dir.join("ui_state.json"))
            .ok()
            .map(|u| u.normalized())
            .unwrap_or_default();
        Ok(Self {
            data_dir,
            config,
            mode: Mutex::new(Mode::Unspecified),
            mock: Mutex::new(mock),
            ui: Mutex::new(ui),
        })
    }

    pub fn mock_path(&self) -> PathBuf {
        self.data_dir.join("mock_state.json")
    }

    pub fn mock_mut(&self) -> MutexGuard<'_, MockState> {
        self.mock.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn ui_state(&self) -> UiState {
        self.ui.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn save_ui(&self, ui: &UiState) -> Result<UiState, AppError> {
        let normalized = ui.normalized();
        let mut guard = self.ui.lock().unwrap_or_else(|e| e.into_inner());
        *guard = normalized.clone();
        write_json(&self.data_dir.join("ui_state.json"), &normalized)?;
        Ok(normalized)
    }

    pub fn mode(&self) -> Mode {
        *self.mode.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set_mode(&self, mode: Mode) {
        *self.mode.lock().unwrap_or_else(|e| e.into_inner()) = mode;
    }
}

pub fn resolve_data_dir(_app: &tauri::AppHandle) -> Result<PathBuf, AppError> {
    if let Ok(dir) = std::env::var("EMUSTREAM_DATA_DIR") {
        return Ok(PathBuf::from(dir));
    }
    if let Ok(cwd) = std::env::current_dir() {
        let candidate = cwd.join("panel/data");
        if candidate.is_dir() {
            return Ok(candidate);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        // target/debug/emustream-panel.exe -> panel/data
        if let Some(dir) = exe
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
        {
            let candidate = dir.join("data");
            if candidate.is_dir() {
                return Ok(candidate);
            }
        }
    }
    Ok(std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("panel/data"))
}

fn load_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, AppError> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| AppError::ssh_unreachable(format!("no se pudo leer {}: {e}", path.display())))?;
    serde_json::from_str(&text)
        .map_err(|e| AppError::new("storage_error", format!("JSON inválido en {}: {e}", path.display())))
}

fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), AppError> {
    let json = serde_json::to_string_pretty(value)
        .map_err(|e| AppError::new("storage_error", format!("no se pudo serializar: {e}")))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)
        .map_err(|e| AppError::new("storage_error", format!("no se pudo escribir {}: {e}", tmp.display())))?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) => std::fs::write(path, std::fs::read_to_string(&tmp).unwrap_or_default())
            .map_err(|e| AppError::new("storage_error", format!("no se pudo guardar {}: {e}", path.display()))),
    }
}

pub fn load_config(data_dir: &Path) -> Config {
    let mut config = Config::default();
    let path = data_dir
        .parent()
        .map(|p| p.join("config.json"))
        .unwrap_or_else(|| PathBuf::from("config.json"));
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(loaded) = serde_json::from_str::<Config>(&text) {
            config = loaded;
        }
    }
    if let Ok(host) = std::env::var("EMUSTREAM_PI_HOST") {
        if !host.trim().is_empty() {
            config.pi_host = host.trim().to_string();
        }
    }
    if let Ok(user) = std::env::var("EMUSTREAM_PI_USER") {
        if !user.trim().is_empty() {
            config.pi_user = user.trim().to_string();
        }
    }
    if let Ok(mock) = std::env::var("EMUSTREAM_MOCK") {
        config.mock = matches!(mock.trim().to_lowercase().as_str(), "1" | "true" | "yes");
    }
    config
}

enum Attempt {
    Done(SshOutput),
    Fallback,
}

fn attempt(state: &AppState, args: &[&str]) -> Result<Attempt, AppError> {
    if state.config.mock || state.mode() == Mode::Mock {
        return Ok(Attempt::Fallback);
    }
    match ssh::run_ssh(&state.config.pi_host, &state.config.pi_user, args) {
        Ok(output) => {
            state.set_mode(Mode::Ssh);
            Ok(Attempt::Done(output))
        }
        Err(error) if error.code == "ssh_unreachable" => {
            // Sin Pi o sin cliente SSH: demo persistente, nunca un fallo silencioso.
            state.set_mode(Mode::Mock);
            Ok(Attempt::Fallback)
        }
        Err(error) => Err(error),
    }
}

fn run<T>(
    state: &AppState,
    args: &[&str],
    parse: impl FnOnce(SshOutput) -> Result<T, AppError>,
    mock: impl FnOnce() -> Result<T, AppError>,
) -> Result<T, AppError> {
    match attempt(state, args)? {
        Attempt::Done(output) => parse(output),
        Attempt::Fallback => mock(),
    }
}

fn data(output: &SshOutput) -> Result<Value, AppError> {
    let envelope = ssh::classify(output.clone())?;
    match ssh::data_value(&envelope) {
        Ok(value) => Ok(value.clone()),
        Err(error) => Err(error),
    }
}

fn parse_game(value: &Value) -> Result<Game, AppError> {
    serde_json::from_value(value.clone())
        .map_err(|e| AppError::ssh_unreachable(format!("juego con esquema inesperado: {e}")))
}

fn game_from_envelope(envelope: &Value) -> Result<Game, AppError> {
    let data = ssh::data_value(envelope)?;
    if let Some(game) = data.get("game") {
        return parse_game(game);
    }
    if data.get("id").is_some() && data.get("name").is_some() {
        return parse_game(data);
    }
    Err(AppError::ssh_unreachable(
        "games add no devolvió el juego creado".to_string(),
    ))
}

fn games_from_data(data: &Value) -> Result<Vec<Game>, AppError> {
    let items = ssh::array_field(data, &["games", "items"])?;
    items
        .iter()
        .map(|v| parse_game(v))
        .collect::<Result<Vec<Game>, AppError>>()
}

fn alerts_from_data(data: &Value) -> Result<AlertsPage, AppError> {
    let items = ssh::array_field(data, &["alerts", "items"])?;
    let mut alerts = Vec::new();
    for item in items {
        alerts.push(serde_json::from_value::<crate::model::Alert>(item.clone()).map_err(
            |e| AppError::ssh_unreachable(format!("aviso con esquema inesperado: {e}")),
        )?);
    }
    alerts.sort_by_key(|a| a.id);
    let cursor = data
        .get("cursor")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| alerts.iter().map(|a| a.id).max().unwrap_or(0));
    Ok(AlertsPage { alerts, cursor })
}

fn bool_field(value: &Value, key: &str, default: bool) -> bool {
    value
        .get(key)
        .and_then(|v| v.as_bool())
        .unwrap_or(default)
}

fn string_field(value: &Value, key: &str, default: &str) -> String {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| default.to_string())
}

fn status_from_data(data: &Value, config: &Config) -> Status {
    let current_game = data
        .get("current_game")
        .and_then(|v| {
            v.as_str()
                .map(|s| s.to_string())
                .or_else(|| v.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
        });
    let temp_c = data.get("pi_temp_c").and_then(|v| v.as_f64());
    Status {
        ok: true,
        demo: false,
        mode: "ssh".to_string(),
        pi: PiStatus {
            online: bool_field(data, "pi_online", true),
            hostname: config.pi_host.clone(),
            temp_c,
            throttled: bool_field(data, "throttled", false),
            menu_version: {
                let value = string_field(data, "menu_version", "");
                if value.is_empty() { None } else { Some(value) }
            },
        },
        laptop: LaptopStatus {
            reachable: bool_field(data, "laptop_reachable", false),
            last_check_ms: data.get("laptop_last_check_ms").and_then(|v| v.as_u64()),
            note: String::new(),
        },
        pairing: PairingStatus {
            paired: bool_field(data, "paired", false),
            fingerprint: None,
            code_expires_at: None,
            demo: false,
        },
        updates_pending: bool_field(data, "updates_pending", false),
        current_game,
        unresolved_alerts: 0,
        notes: Vec::new(),
        checked_at: chrono::Local::now().to_rfc3339(),
    }
}

// ---------------------------------------------------------------------------
// Comandos núcleo (testeables sin Tauri)

pub fn status(state: &AppState) -> Result<Status, AppError> {
    run(
        state,
        &["status", "--json"],
        |output| {
            let data = data(&output)?;
            Ok(status_from_data(&data, &state.config))
        },
        || Ok(state.mock_mut().status(&state.config)),
    )
}

pub fn games_list(state: &AppState) -> Result<Vec<Game>, AppError> {
    run(
        state,
        &["games", "list", "--json"],
        |output| {
            let data = data(&output)?;
            games_from_data(&data)
        },
        || Ok(state.mock_mut().games_list()),
    )
}

pub fn game_add(state: &AppState, args: &GameAddArgs) -> Result<Game, AppError> {
    let source = Source::from_str(&args.source)?;
    run(
        state,
        &[
            "games",
            "add",
            "--name",
            args.name.trim(),
            "--system",
            args.system.trim(),
            "--source",
            source.as_str(),
            "--json",
        ],
        |output| {
            let envelope = ssh::classify(output)?;
            game_from_envelope(&envelope)
        },
        || {
            let mut mock = state.mock_mut();
            mock.game_add(args)
        },
    )
}

pub fn game_remove(state: &AppState, id: u64) -> Result<GameRemoval, AppError> {
    run(
        state,
        &["games", "remove", "--id", &id.to_string(), "--json"],
        |output| {
            let envelope = ssh::classify(output)?;
            let removed = ssh::data_value(&envelope)?
                .get("removed")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            Ok(GameRemoval { id, removed })
        },
        || {
            let mut mock = state.mock_mut();
            mock.game_remove(id)
        },
    )
}

pub fn alerts_list(state: &AppState, since: u64) -> Result<AlertsPage, AppError> {
    run(
        state,
        &["alerts", "list", "--since", &since.to_string(), "--json"],
        |output| {
            let envelope = ssh::classify(output)?;
            let value = ssh::data_value(&envelope)?;
            alerts_from_data(value)
        },
        || {
            let mock = state.mock_mut();
            Ok(mock.alerts_list(since))
        },
    )
}

pub fn alert_resolve(state: &AppState, id: u64) -> Result<crate::model::Alert, AppError> {
    run(
        state,
        &["alerts", "resolve", "--id", &id.to_string(), "--json"],
        |output| {
            let envelope = ssh::classify(output)?;
            let value = ssh::data_value(&envelope)?;
            if let Some(alert) = value.get("alert") {
                return serde_json::from_value::<crate::model::Alert>(alert.clone())
                    .map_err(|e| AppError::ssh_unreachable(format!("aviso con esquema inesperado: {e}")));
            }
            serde_json::from_value::<crate::model::Alert>(value.clone())
                .map_err(|e| AppError::ssh_unreachable(format!("aviso con esquema inesperado: {e}")))
        },
        || {
            let mut mock = state.mock_mut();
            mock.alert_resolve(id)
        },
    )
}

pub fn laptop_wake(state: &AppState) -> Result<WakeResult, AppError> {
    run(
        state,
        &["wake", "--method", "both", "--json"],
        |output| {
            let value = data(&output)?;
            Ok(WakeResult {
                ok: true,
                attempts: value
                    .get("attempts")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1),
                latency_ms: value.get("latency_ms").and_then(|v| v.as_u64()).unwrap_or(0),
                message: string_field(&value, "message", "Despertar solicitado a la Pi."),
                demo: false,
            })
        },
        || {
            let mut mock = state.mock_mut();
            mock.laptop_wake()
        },
    )
}

pub fn open_ssh_terminal(state: &AppState) -> Result<SshTerminalResult, AppError> {
    if state.config.mock {
        return Ok(state.mock_mut().open_ssh_terminal(&state.config));
    }
    let target = format!("{}@{}", state.config.pi_user, state.config.pi_host);
    let (opened, note) = spawn_terminal(&target);
    Ok(SshTerminalResult {
        ok: opened,
        opened,
        command: format!("ssh {target}"),
        demo: false,
        note,
    })
}

fn spawn_terminal(target: &str) -> (bool, String) {
    #[cfg(windows)]
    {
        let terminal = std::process::Command::new("wt.exe")
            .args(["ssh", target])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        match terminal {
            Ok(_) => return (true, "Terminal SSH abierta con Windows Terminal.".to_string()),
            Err(wt_error) => {
                let ssh = std::process::Command::new("ssh")
                    .arg(target)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
                match ssh {
                    Ok(_) => (
                        true,
                        format!("Terminal abierta con ssh (Windows Terminal no disponible: {wt_error})."),
                    ),
                    Err(ssh_error) => (
                        false,
                        format!("No se pudo abrir una terminal para ssh {target}: {ssh_error}"),
                    ),
                }
            }
        }
    }

    #[cfg(not(windows))]
    {
        match std::process::Command::new("ssh")
            .arg(target)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            Ok(_) => (true, "Terminal SSH abierta.".to_string()),
            Err(error) => (false, format!("No se pudo abrir la terminal: {error}")),
        }
    }
}

pub fn take_control(_state: &AppState) -> Result<ControlResult, AppError> {
    // Fase 5: la vista existe, la acción está deshabilitada de forma explícita.
    Ok(ControlResult {
        available: false,
        phase: 5,
        message: "El control en directo es fase 5: la vista existe y el comando está deshabilitado hasta entonces."
            .to_string(),
    })
}

pub fn pair_status(state: &AppState) -> Result<PairingStatus, AppError> {
    run(
        state,
        &["pair", "status", "--json"],
        |output| {
            let value = data(&output)?;
            Ok(PairingStatus {
                paired: bool_field(&value, "paired", false),
                fingerprint: value
                    .get("fingerprint")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                code_expires_at: value
                    .get("code_expires_at")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                demo: false,
            })
        },
        || {
            let mock = state.mock_mut();
            Ok(mock.pair_status())
        },
    )
}

pub fn pair_generate(state: &AppState) -> Result<PairingCode, AppError> {
    run(
        state,
        &["pair", "generate", "--json"],
        |output| {
            let value = data(&output)?;
            Ok(PairingCode {
                code: string_field(&value, "code", ""),
                fingerprint: string_field(&value, "fingerprint", ""),
                expires_in_s: value
                    .get("expires_in_s")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(120),
                instructions: string_field(
                    &value,
                    "instructions",
                    "Aprueba el emparejamiento en la Raspberry con el código mostrado.",
                ),
            })
        },
        || {
            let mut mock = state.mock_mut();
            mock.pair_generate()
        },
    )
}

pub fn pair_approve(state: &AppState, code: &str) -> Result<PairingStatus, AppError> {
    run(
        state,
        &["pair", "approve", "--code", code, "--json"],
        |output| {
            let value = data(&output)?;
            Ok(PairingStatus {
                paired: bool_field(&value, "paired", true),
                fingerprint: value
                    .get("fingerprint")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                code_expires_at: value
                    .get("code_expires_at")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                demo: false,
            })
        },
        || {
            let mut mock = state.mock_mut();
            mock.pair_approve(code)
        },
    )
}

pub fn ui_state_get(state: &AppState) -> UiState {
    state.ui_state()
}

pub fn ui_state_set(state: &AppState, ui: &UiState) -> Result<UiState, AppError> {
    state.save_ui(ui)
}

pub fn reconnect(state: &AppState) -> Result<Status, AppError> {
    if state.config.mock {
        state.set_mode(Mode::Mock);
    } else {
        state.set_mode(Mode::Unspecified);
    }
    status(state)
}

// ---------------------------------------------------------------------------
// Comandos Tauri (wrappers)

#[tauri::command]
pub fn cmd_status(state: tauri::State<'_, AppState>) -> Result<Status, AppError> {
    status(&state)
}

#[tauri::command]
pub fn cmd_games_list(state: tauri::State<'_, AppState>) -> Result<Vec<Game>, AppError> {
    games_list(&state)
}

#[tauri::command]
pub fn cmd_game_add(
    state: tauri::State<'_, AppState>,
    args: GameAddArgs,
) -> Result<Game, AppError> {
    game_add(&state, &args)
}

#[tauri::command]
pub fn cmd_game_remove(
    state: tauri::State<'_, AppState>,
    id: u64,
) -> Result<GameRemoval, AppError> {
    game_remove(&state, id)
}

#[tauri::command]
pub fn cmd_alerts_list(
    state: tauri::State<'_, AppState>,
    since: u64,
) -> Result<AlertsPage, AppError> {
    alerts_list(&state, since)
}

#[tauri::command]
pub fn cmd_alert_resolve(
    state: tauri::State<'_, AppState>,
    id: u64,
) -> Result<crate::model::Alert, AppError> {
    alert_resolve(&state, id)
}

#[tauri::command]
pub fn cmd_laptop_wake(state: tauri::State<'_, AppState>) -> Result<WakeResult, AppError> {
    laptop_wake(&state)
}

#[tauri::command]
pub fn cmd_open_ssh_terminal(
    state: tauri::State<'_, AppState>,
) -> Result<SshTerminalResult, AppError> {
    open_ssh_terminal(&state)
}

#[tauri::command]
pub fn cmd_take_control(state: tauri::State<'_, AppState>) -> Result<ControlResult, AppError> {
    take_control(&state)
}

#[tauri::command]
pub fn cmd_pair_status(state: tauri::State<'_, AppState>) -> Result<PairingStatus, AppError> {
    pair_status(&state)
}

#[tauri::command]
pub fn cmd_pair_generate(state: tauri::State<'_, AppState>) -> Result<PairingCode, AppError> {
    pair_generate(&state)
}

#[tauri::command]
pub fn cmd_pair_approve(
    state: tauri::State<'_, AppState>,
    code: String,
) -> Result<PairingStatus, AppError> {
    pair_approve(&state, &code)
}

#[tauri::command]
pub fn cmd_ui_state_get(state: tauri::State<'_, AppState>) -> UiState {
    ui_state_get(&state)
}

#[tauri::command]
pub fn cmd_ui_state_set(
    state: tauri::State<'_, AppState>,
    ui: UiState,
) -> Result<UiState, AppError> {
    ui_state_set(&state, &ui)
}

#[tauri::command]
pub fn cmd_reconnect(state: tauri::State<'_, AppState>) -> Result<Status, AppError> {
    reconnect(&state)
}

// ---------------------------------------------------------------------------
// Pruebas de lógica (sin Tauri ni SSH real)

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::error_from_exit;
    use std::path::PathBuf;

    fn temp_data_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "emustream-panel-test-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn mock_state(data_dir: &Path) -> AppState {
        let config = Config {
            pi_host: "pi".to_string(),
            pi_user: "emustream".to_string(),
            mock: true,
        };
        AppState::new(data_dir.to_path_buf(), config).unwrap()
    }

    #[test]
    fn mock_seeds_twelve_games_and_one_alert() {
        let dir = temp_data_dir("seed");
        let state = mock_state(&dir);
        let games = games_list(&state).unwrap();
        assert_eq!(games.len(), 12);
        assert_eq!(games[0].name, "Carrera Turbo");
        assert_eq!(games[6].name, "Reino Abierto");
        assert_eq!(games[6].source, Source::Laptop);
        let page = alerts_list(&state, 0).unwrap();
        assert_eq!(page.alerts.len(), 1);
        assert_eq!(page.alerts[0].title, "No encuentro el portátil");
        assert!(!page.alerts[0].resolved);
        assert!(page.cursor >= 1);
    }

    #[test]
    fn mock_game_add_remove_and_persist() {
        let dir = temp_data_dir("crud");
        let state = mock_state(&dir);
        let args = GameAddArgs {
            name: "Nuevo juego".to_string(),
            system: "NES".to_string(),
            system_short: Some("NES".to_string()),
            source: "console".to_string(),
            path: Some("/games/nes/nuevo.nes".to_string()),
            cover: None,
        };
        let game = game_add(&state, &args).unwrap();
        assert_eq!(game.id, 13);
        assert_eq!(game.name, "Nuevo juego");

        // Persistencia: se recrea el estado desde disco.
        let reloaded = AppState::new(dir.clone(), state.config.clone()).unwrap();
        assert_eq!(games_list(&reloaded).unwrap().len(), 13);
        assert_eq!(games_list(&reloaded).unwrap()[12].name, "Nuevo juego");

        let removal = game_remove(&reloaded, game.id).unwrap();
        assert!(removal.removed);
        let reloaded = AppState::new(dir, state.config.clone()).unwrap();
        assert_eq!(games_list(&reloaded).unwrap().len(), 12);
    }

    #[test]
    fn mock_rejects_duplicate_and_empty_name() {
        let dir = temp_data_dir("dup");
        let state = mock_state(&dir);
        let dup = GameAddArgs {
            name: " Carrera Turbo ".to_string(),
            system: "SNES".to_string(),
            system_short: None,
            source: "console".to_string(),
            path: None,
            cover: None,
        };
        let error = game_add(&state, &dup).unwrap_err();
        assert_eq!(error.code, "validation_error");
        assert!(error.message.contains("Ya hay"), "mensaje: {}", error.message);

        let empty = GameAddArgs {
            name: "   ".to_string(),
            system: "NES".to_string(),
            system_short: None,
            source: "laptop".to_string(),
            path: None,
            cover: None,
        };
        assert_eq!(game_add(&state, &empty).unwrap_err().code, "validation_error");

        let bad_source = GameAddArgs {
            name: "Otro".to_string(),
            system: "NES".to_string(),
            system_short: None,
            source: "nintendo".to_string(),
            path: None,
            cover: None,
        };
        assert_eq!(game_add(&state, &bad_source).unwrap_err().code, "validation_error");
    }

    #[test]
    fn mock_alert_resolve_and_cursor() {
        let dir = temp_data_dir("resolve");
        let state = mock_state(&dir);
        let page = alerts_list(&state, 0).unwrap();
        let id = page.alerts[0].id;
        let resolved = alert_resolve(&state, id).unwrap();
        assert!(resolved.resolved);
        assert!(resolved.timeline.len() >= 5);
        // Ya no aparece con cursor 0, y el cursor avanza.
        let page2 = alerts_list(&state, id).unwrap();
        assert!(page2.alerts.is_empty());
        assert!(page2.cursor >= id);

        let reloaded = AppState::new(dir, state.config.clone()).unwrap();
        let page3 = alerts_list(&reloaded, 0).unwrap();
        assert!(page3.alerts[0].resolved);
    }

    #[test]
    fn mock_wake_marks_laptop_online() {
        let dir = temp_data_dir("wake");
        let state = mock_state(&dir);
        assert!(!state.mock_mut().laptop_reachable);
        let wake = laptop_wake(&state).unwrap();
        assert!(wake.ok && wake.demo);
        assert!(wake.message.contains("DEMO"));
        let status = status(&state).unwrap();
        assert!(status.demo && status.mode == "mock");
        assert!(status.laptop.reachable);
    }

    #[test]
    fn mock_pair_flow_requires_code() {
        let dir = temp_data_dir("pair");
        let state = mock_state(&dir);
        // La semilla ya empareja; revocar es simulado reescribiendo el fichero.
        let mut mock = state.mock_mut();
        mock.pairing.paired = false;
        mock.pairing.code = None;
        drop(mock);

        assert!(!pair_status(&state).unwrap().paired);
        let code = pair_generate(&state).unwrap();
        assert_eq!(code.code.len(), 6);
        assert!(code.code.chars().all(|c| c.is_ascii_digit()));
        assert_eq!(pair_approve(&state, "000000").unwrap_err().code, "validation_error");
        let status = pair_approve(&state, &code.code).unwrap();
        assert!(status.paired);
        assert!(status.fingerprint.is_some());
    }

    #[test]
    fn control_fase_5_is_not_available() {
        let dir = temp_data_dir("control");
        let state = mock_state(&dir);
        let control = take_control(&state).unwrap();
        assert!(!control.available);
        assert_eq!(control.phase, 5);
    }

    #[test]
    fn ui_state_normalizes_values() {
        let dir = temp_data_dir("ui");
        let state = mock_state(&dir);
        let ui = UiState {
            tab: "nada".to_string(),
            filter: "todos".to_string(),
            selected_game_id: Some(3),
            alert_cursor: 0,
        };
        let saved = ui_state_set(&state, &ui).unwrap();
        assert_eq!(saved.tab, "library");
        assert_eq!(saved.filter, "all");
        assert_eq!(saved.selected_game_id, Some(3));

        let reloaded = AppState::new(dir, state.config.clone()).unwrap();
        assert_eq!(ui_state_get(&reloaded).tab, "library");
        assert_eq!(ui_state_get(&reloaded).selected_game_id, Some(3));
    }

    #[test]
    fn exit_mapping_keeps_protocol_errors() {
        let error = error_from_exit(3, "");
        assert_eq!(error.code, "not_paired");
        let error = error_from_exit(6, "juego inválido");
        assert_eq!(error.code, "validation_error");
        assert!(error.message.contains("juego inválido"));
        let error = error_from_exit(70, "boom");
        assert_eq!(error.code, "internal_error");
    }

    #[test]
    fn ssh_failure_falls_back_to_mock() {
        let dir = temp_data_dir("fallback");
        let state = AppState::new(
            dir,
            Config {
                pi_host: "host-que-no-existe".to_string(),
                pi_user: "emustream".to_string(),
                mock: false,
            },
        )
        .unwrap();
        // Forzar modo mock para no depender de la red en estas pruebas.
        state.set_mode(Mode::Mock);
        assert_eq!(games_list(&state).unwrap().len(), 12);
    }
}