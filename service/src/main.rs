//! `emustreamctl`: frontera CLI/servicio del proyecto emustream.
//!
//! Todo stdout es JSON de una línea (`ok`, `data`/`error`, `ts`). Los errores
//! esperados usan los códigos de `docs/PROTOCOL.md` (2/3/4/5/6/70).

mod alerts;
mod cli;
mod config;
mod error;
mod library;
mod pairing;
mod power;
mod sanitize;
mod saves;
mod seed_games;
mod state;
mod updates;
mod util;
mod wake;

use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, Stdio};

use serde_json::{json, Value};

use crate::alerts::{NewAlert, RETRY_SECS};
use crate::cli::{Command, Options};
use crate::config::Paths;
use crate::error::{print_error, print_ok, EmuError, Result};
use crate::library::NewGame;
use crate::power::PowerAction;
use crate::seed_games::Source;
use crate::state::{Launch, State};
use crate::util::{now_epoch, remap_path};
use crate::wake::WakeMethod;

const ABOUT: &str = "emustreamctl - frontera CLI/servicio de emustream (Raspberry Pi 3B+)";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match cli::parse(&args) {
        Ok(opts) => run(&opts),
        Err(e) => {
            print_error(&e);
            e.exit_code()
        }
    };
    std::process::exit(code);
}

fn run(opts: &Options) -> i32 {
    let paths = match Paths::load(opts.root.clone(), opts.config.clone()) {
        Ok(paths) => paths,
        Err(e) => {
            print_error(&e);
            return e.exit_code();
        }
    };

    let needs_pair = !matches!(
        opts.command,
        Command::Status
            | Command::PairGenerate
            | Command::PairApprove { .. }
            | Command::PairStatus
            | Command::SelfTest
            | Command::EmuStub
            | Command::Help
    );
    if needs_pair {
        if let Err(e) = pairing::require_paired(&paths) {
            print_error(&e);
            return e.exit_code();
        }
    }

    match execute(opts, &paths) {
        Ok(data) => {
            print_ok(&data);
            0
        }
        Err(e) => {
            print_error(&e);
            e.exit_code()
        }
    }
}

fn execute(opts: &Options, paths: &Paths) -> Result<Value> {
    let result: Result<Value> = match &opts.command {
        Command::Help => Ok(help_json()),

        Command::Status => status(&paths),

        Command::GamesList => {
            let lib = library::load(&paths)?;
            Ok(json!({
                "games": lib.games.iter().map(|g| g.info()).collect::<Vec<_>>(),
                "count": lib.games.len(),
            }))
        }

        Command::GamesAdd {
            name,
            system,
            source,
            path,
            cover,
            enabled,
        } => {
            let req = NewGame {
                name: name.clone(),
                system: system.clone(),
                source: *source,
                path: path.clone(),
                cover: cover.clone(),
                enabled: *enabled,
            };
            let game = library::add(&paths, req)?;
            Ok(json!({
                "game": game,
                "message": format!("juego '{name}' añadido a la biblioteca"),
            }))
        }

        Command::GamesRemove { id } => {
            let removed = library::remove(&paths, *id, opts.yes)?;
            Ok(json!({
                "removed": removed,
                "message": if removed.saves_kept {
                    "juego eliminado; se conservaron sus guardados (usa --yes para borrarlos)"
                } else {
                    "juego y guardados eliminados"
                },
            }))
        }

        Command::Launch { game_id } => launch(&paths, *game_id, opts.force),

        Command::SavesList { game_id } => {
            let saves = saves::inspect(&paths, *game_id)?;
            Ok(serde_json::to_value(&saves).unwrap_or_else(|_| json!({})))
        }

        Command::SavesBackup { game_id } => {
            let result = saves::backup_to_pc(&paths, *game_id)?;
            Ok(json!({ "backup": result }))
        }

        Command::SavesCopy { game_id, from, to } => {
            let result = saves::copy_slot(&paths, *game_id, *from, *to)?;
            Ok(json!({ "copy": result }))
        }

        Command::SavesRestore { game_id, from } => {
            let result = saves::restore_slot(&paths, *game_id, *from)?;
            Ok(json!({ "restore": result }))
        }

        Command::SavesRotate { game_id } => {
            let result = saves::rotate(&paths, *game_id)?;
            Ok(json!({ "rotation": result }))
        }

        Command::AlertsList { since } => {
            let since = alerts::parse_since(since)?;
            let list = alerts::list(&paths, since)?;
            Ok(
                json!({ "alerts": list.alerts, "count": list.count, "since_epoch": list.since_epoch }),
            )
        }

        Command::AlertsSend {
            game_id,
            kind,
            message,
            logs,
        } => {
            let req = NewAlert {
                game_id: *game_id,
                kind: kind.clone(),
                message: message.clone(),
                logs: logs.as_ref().map(|p| p.display().to_string()),
            };
            let result = alerts::send(&paths, &req)?;
            Ok(json!({
                "id": result.alert.id,
                "status": result.alert.status,
                "sent": result.sent,
                "queued": result.queued,
                "attempts": result.alert.attempts,
                "next_attempt_in_secs": result.next_attempt_in_secs,
                "replacements": result.alert.replacements,
                "alert": result.alert,
            }))
        }

        Command::AlertsResolve { id, by } => {
            let alert = alerts::resolve(&paths, id, by)?;
            Ok(json!({ "alert": alert }))
        }

        Command::AlertsRetry => {
            let summary = alerts::retry_due(&paths)?;
            Ok(json!({ "retry": summary, "retry_secs": RETRY_SECS }))
        }

        Command::Wake { method } => {
            let result =
                wake::wake(&paths.config, *method, opts.dry_run).map_err(wake::wake_error)?;
            Ok(json!({ "wake": result }))
        }

        Command::Power { action } => power(&paths, *action, opts.force, opts.dry_run),

        Command::UpdateCheck => {
            let result = updates::check(&paths)?;
            Ok(json!({ "update": result }))
        }

        Command::UpdateApply => {
            let result = updates::apply(&paths)?;
            Ok(json!({ "update": result }))
        }

        Command::UpdateRollback => {
            let result = updates::rollback(&paths)?;
            Ok(json!({ "update": result }))
        }

        Command::PairGenerate => {
            let result = pairing::generate(&paths)?;
            Ok(json!({ "pairing": result }))
        }

        Command::PairApprove { pubkey, token } => {
            pairing::approve(&paths, pubkey, token)?;
            let status = pairing::status(&paths)?;
            Ok(json!({ "pairing": status }))
        }

        Command::PairStatus => {
            let status = pairing::status(&paths)?;
            Ok(json!({ "pairing": status }))
        }

        Command::EmuStub => {
            // Simulador de emulador para pruebas: registra la invocación.
            let log = paths.data_dir.join("logs").join("emulator-calls.log");
            std::fs::create_dir_all(log.parent().unwrap_or_else(|| Path::new(".")))
                .map_err(|e| EmuError::internal(format!("no se pudo crear logs/: {e}")))?;
            let line = format!(
                "{} args={}\n",
                crate::util::now_rfc3339(),
                std::env::args().skip(1).collect::<Vec<_>>().join(" ")
            );
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log)
                .map_err(|e| {
                    EmuError::internal(format!("no se pudo abrir {}: {e}", log.display()))
                })?;
            file.write_all(line.as_bytes()).map_err(|e| {
                EmuError::internal(format!("no se pudo escribir {}: {e}", log.display()))
            })?;
            Ok(json!({ "stub": true, "log": log.display().to_string() }))
        }

        Command::SelfTest => self_test(&paths),
    };

    result
}

fn help_json() -> Value {
    json!({
        "name": "emustreamctl",
        "about": ABOUT,
        "exit_codes": {
            "0": "OK",
            "2": "uso incorrecto / comando desconocido",
            "3": "no emparejado o no autorizado",
            "4": "dependencia no disponible",
            "5": "conflicto de estado",
            "6": "validación de datos",
            "70": "error interno"
        },
        "commands": [
            "status",
            "games list | games add --name --system --source console|laptop --path --cover | games remove --id [--yes]",
            "launch --game ID [--force]",
            "saves list --game ID | saves backup --game ID | saves copy --game ID --from current --to prev-1 | saves restore --game ID --from prev-1 | saves rotate --game ID",
            "alerts list --since EPOCH|RFC3339 | alerts send --game ID --kind K --message TEXT [--logs FILE] | alerts resolve --id ID [--by s7] | alerts retry",
            "wake [--method both|ethernet|wifi]",
            "power shutdown|reboot [--force] [--dry-run]",
            "update check | update apply | update rollback",
            "pair generate | pair approve --pubkey HEX --token CODE | pair status",
            "emu-stub (gancho de pruebas: registra la invocación del emulador)",
            "self-test"
        ],
        "notes": [
            "Siempre JSON en stdout, una línea.",
            "Sin emparejamiento solo status, pair generate/approve/status y self-test funcionan.",
            "Los respaldos van al PC de administración, nunca al portátil.",
            "Los logs se sanitizan (password/secret/token/key/SSID/PSK/URLs con credenciales) antes de enviar."
        ]
    })
}

fn status(paths: &Paths) -> Result<Value> {
    paths
        .ensure_dirs()
        .map_err(|e| EmuError::internal(e.message))?;
    let config = &paths.config;
    let lib = library::load(paths)?;
    let state = State::load(&paths.state_file())?;
    let pairing = pairing::status(paths)?;
    let laptop = wake::laptop_status(config);

    let temp_c = read_thermal(paths).map(|mili| mili as f64 / 1000.0);
    let throttled = read_throttled(paths);

    let updates_pending = match updates::check(paths) {
        Ok(check) => check.updates_pending,
        Err(e) => {
            eprintln!("advertencia: no se pudo comprobar actualizaciones: {e}");
            false
        }
    };

    let menu_version = if config.pi.menu_version.trim().is_empty() {
        env!("CARGO_PKG_VERSION").to_string()
    } else {
        config.pi.menu_version.clone()
    };

    Ok(json!({
        "pi_online": true,
        "pi_temp_c": temp_c,
        "throttled": throttled,
        "menu_version": menu_version,
        "paired": pairing.paired,
        "laptop_reachable": laptop.reachable,
        "current_game": state.current_game,
        "save_dir": paths.saves_root().display().to_string(),
        "updates_pending": updates_pending,
        "library_games": lib.games.len(),
        "laptop": laptop,
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

fn read_thermal(paths: &Paths) -> Option<u64> {
    let path = match &paths.root {
        Some(root) => remap_path(Path::new("/sys/class/thermal/thermal_zone0/temp"), root),
        None => PathBuf::from("/sys/class/thermal/thermal_zone0/temp"),
    };
    std::fs::read_to_string(path)
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
}

fn read_throttled(paths: &Paths) -> bool {
    let path = match &paths.root {
        Some(root) => remap_path(
            Path::new("/sys/devices/platform/soc/soc:firmware/throttled"),
            root,
        ),
        None => PathBuf::from("/sys/devices/platform/soc/soc:firmware/throttled"),
    };
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| t.trim().parse::<u32>().ok())
        .map(|v| v != 0)
        .unwrap_or(false)
}

fn launch(paths: &Paths, game_id: u32, force: bool) -> Result<Value> {
    let game = library::get(paths, game_id)?;
    if game.source == Source::Console && game.path.trim().is_empty() {
        return Err(EmuError::validation(format!(
            "el juego '{}' no tiene una imagen asignada (path vacío)",
            game.name
        ))
        .with_error_code("game_no_image"));
    }

    let mut state = State::load(&paths.state_file())?;
    if let Some(current) = state.current_game {
        if current == game_id && !force {
            return Err(EmuError::conflict(format!(
                "el juego '{}' ya está en ejecución (usa --force para reiniciar)",
                game.name
            ))
            .with_error_code("already_running"));
        }
        if current != game_id && !force {
            return Err(EmuError::conflict(format!(
                "ya hay una partida activa (juego {current}); cierra la partida o usa --force"
            ))
            .with_error_code("already_running"));
        }
    }

    let mode = if game.source == Source::Laptop {
        match wake::wake(&paths.config, WakeMethod::Both, false) {
            Ok(result) if result.reachable => "wake",
            Ok(result) => {
                return Err(
                    EmuError::dependency(format!("laptop_unreachable: {}", result.message))
                        .with_error_code("laptop_unreachable"),
                )
            }
            Err(e) => return Err(e.with_error_code("laptop_unreachable")),
        }
    } else {
        "console"
    };

    let launch_id = format!("launch-{}-{}", now_epoch(), short_id());
    let emulator_pid = if game.source == Source::Laptop {
        // El streaming/resolución es fase 3 (fuera de alcance): solo despertar y verificar.
        None
    } else {
        start_emulator(paths, &game, &launch_id)?
    };

    let started_at = crate::util::now_rfc3339();
    state.current_game = Some(game_id);
    state.current_launch = Some(Launch {
        launch_id: launch_id.clone(),
        game_id,
        source: game.source.as_str().to_string(),
        started_at: started_at.clone(),
        emulator_pid,
        mode: mode.to_string(),
    });
    state.save(&paths.state_file())?;

    Ok(json!({
        "launch_id": launch_id,
        "game_id": game_id,
        "game_name": game.name,
        "source": game.source.as_str(),
        "mode": mode,
        "emulator_pid": emulator_pid,
        "started_at": started_at,
        "forced": force,
        "note": if game.source == Source::Laptop {
            "portátil despertado y verificado; el streaming/resolución es fase 3 (fuera de alcance)"
        } else {
            "emulador iniciado con el juego"
        },
    }))
}

fn start_emulator(
    paths: &Paths,
    game: &crate::seed_games::Game,
    launch_id: &str,
) -> Result<Option<u32>> {
    let program = paths.config.emulator.program.trim();
    if program.is_empty() {
        return Ok(None);
    }
    let exe = match which_in_path(program) {
        Some(p) => p,
        None => {
            return Err(EmuError::dependency(format!(
                "emulator_unavailable: '{program}' no está en PATH"
            ))
            .with_error_code("emulator_unavailable"))
        }
    };

    let mut cmd = ProcessCommand::new(&exe);
    cmd.args(&paths.config.emulator.args);
    if !game.path.trim().is_empty() {
        let image = paths.data_dir.join(&game.path);
        if image.exists() {
            cmd.arg(image);
        } else {
            return Err(EmuError::validation(format!(
                "la imagen del juego no existe: {}",
                image.display()
            ))
            .with_error_code("game_no_image"));
        }
    }

    let logs = paths.data_dir.join("logs");
    std::fs::create_dir_all(&logs)
        .map_err(|e| EmuError::internal(format!("no se pudo crear {}: {e}", logs.display())))?;
    let log = logs.join(format!("emulator-{launch_id}.log"));
    let stdout = Stdio::from(
        std::fs::File::create(&log)
            .map_err(|e| EmuError::internal(format!("no se pudo crear {}: {e}", log.display())))?,
    );
    cmd.stdout(stdout).stderr(Stdio::from(
        std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&log)
            .map_err(|e| EmuError::internal(format!("no se pudo abrir {}: {e}", log.display())))?,
    ));

    let child = cmd.spawn().map_err(|e| {
        EmuError::dependency(format!(
            "emulator_spawn_failed: no se pudo ejecutar {}: {e}",
            exe.display()
        ))
        .with_error_code("emulator_spawn_failed")
    })?;
    Ok(Some(child.id()))
}

/// Búsqueda mínima en PATH (sin dependencias).
fn which_in_path(program: &str) -> Option<PathBuf> {
    if Path::new(program).is_file() {
        return Some(PathBuf::from(program));
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "bat", "cmd"] {
                let with_ext = dir.join(format!("{program}.{ext}"));
                if with_ext.is_file() {
                    return Some(with_ext);
                }
            }
        }
    }
    None
}

fn power(paths: &Paths, action: PowerAction, force: bool, dry_run: bool) -> Result<Value> {
    let state = State::load(&paths.state_file())?;
    let plan = power::plan(&paths.config, action, force, dry_run, state.current_game)?;
    if dry_run {
        return Ok(json!({
            "dry_run": true,
            "plan": plan,
            "message": "no se ejecutó ningún comando",
        }));
    }
    power::execute(&plan)?;
    Ok(json!({
        "action": plan.action,
        "executed": true,
        "program": plan.program,
        "args": plan.args,
        "message": plan.message,
    }))
}

fn self_test(paths: &Paths) -> Result<Value> {
    let mut checks: Vec<Value> = Vec::new();

    // Configuración: ya cargada para llegar aquí.
    checks.push(
        json!({"name": "config", "ok": true, "path": paths.config_path.display().to_string()}),
    );

    // Escritura en data_dir.
    let probe = paths.data_dir.join(".self-test.tmp");
    let writable = match std::fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(e) => {
            checks.push(json!({"name": "data_dir_writable", "ok": false, "error": e.to_string()}));
            return Err(EmuError::dependency(format!(
                "self_test_failed: data_dir no escribible: {e}"
            ))
            .with_error_code("self_test_failed"));
        }
    };
    if writable {
        checks.push(json!({"name": "data_dir_writable", "ok": true, "path": paths.data_dir.display().to_string()}));
    }

    // Biblioteca (crea la semilla si no existe).
    match library::load(paths) {
        Ok(lib) => checks.push(json!({"name": "library", "ok": true, "games": lib.games.len()})),
        Err(e) => checks.push(json!({"name": "library", "ok": false, "error": e.message})),
    }

    // Directorios de cola/enviados.
    let dirs_ok = paths.ensure_dirs().is_ok() && {
        let probe = paths.queue_dir().join(".self-test.tmp");
        match std::fs::write(&probe, b"ok") {
            Ok(()) => {
                let _ = std::fs::remove_file(&probe);
                true
            }
            Err(_) => false,
        }
    };
    checks.push(json!({"name": "queue_dir", "ok": dirs_ok}));

    // Emparejamiento (lectura).
    let pair_ok = pairing::status(paths).is_ok();
    checks.push(json!({"name": "pairing_readable", "ok": pair_ok}));

    let ok = checks.iter().all(|c| c["ok"].as_bool().unwrap_or(false));
    Ok(json!({
        "ok": ok,
        "checks": checks,
        "version": env!("CARGO_PKG_VERSION"),
        "root": paths.root.as_ref().map(|p| p.display().to_string()),
    }))
}

/// Utilidades de test: id corto sin dependencias.
fn short_id() -> String {
    use rand::RngCore;
    let mut buf = [0u8; 4];
    rand::thread_rng().fill_bytes(&mut buf);
    let mut out = String::with_capacity(8);
    for b in buf {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Re-export para pruebas integradoras que quieran crear un contexto.
pub fn test_paths(root: PathBuf, config: PathBuf) -> Result<Paths> {
    Paths::load(Some(root), Some(config))
}
