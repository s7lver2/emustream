//! Modelos compartidos entre el backend Tauri y las respuestas de `emustreamctl`.
//!
//! Convención del protocolo (docs/PROTOCOL.md): JSON en stdout con `ok` booleano,
//! errores esperados con código de salida distinto de 0. Aquí se normalizan a structs
//! tipadas y a `AppError` con un código ASCII estable para el frontend.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Origen del juego: `console` = Raspberry Pi (emulador local), `laptop` = portátil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Console,
    Laptop,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Console => "console",
            Source::Laptop => "laptop",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Source::Console => "Raspberry",
            Source::Laptop => "Portátil",
        }
    }
}

impl std::str::FromStr for Source {
    type Err = AppError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_lowercase().as_str() {
            "console" | "raspberry" | "consola" => Ok(Source::Console),
            "laptop" | "portatil" | "portátil" => Ok(Source::Laptop),
            other => Err(AppError::validation_error(format!(
                "origen desconocido «{other}»: usa console (Raspberry) o laptop (Portátil)"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: u64,
    pub name: String,
    pub system: String,
    pub system_short: String,
    pub source: Source,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emulator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineEntry {
    pub at: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Alert {
    pub id: u64,
    pub created_at: String,
    pub game_id: Option<u64>,
    pub game_name: String,
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub location: String,
    pub timeline: Vec<TimelineEntry>,
    #[serde(default)]
    pub resolved: bool,
    #[serde(default)]
    pub retryable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertsPage {
    pub alerts: Vec<Alert>,
    pub cursor: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRemoval {
    pub id: u64,
    pub removed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WakeResult {
    pub ok: bool,
    pub attempts: u64,
    pub latency_ms: u64,
    pub message: String,
    pub demo: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshTerminalResult {
    pub ok: bool,
    pub opened: bool,
    pub command: String,
    pub demo: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlResult {
    pub available: bool,
    pub phase: u8,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingStatus {
    pub paired: bool,
    pub fingerprint: Option<String>,
    pub code_expires_at: Option<String>,
    pub demo: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingCode {
    pub code: String,
    pub fingerprint: String,
    pub expires_in_s: u64,
    pub instructions: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PiStatus {
    pub online: bool,
    pub hostname: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temp_c: Option<f64>,
    #[serde(default)]
    pub throttled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menu_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaptopStatus {
    pub reachable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_check_ms: Option<u64>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub ok: bool,
    /// `true` cuando el backend es el mock local: la UI muestra la etiqueta DEMO.
    pub demo: bool,
    pub mode: String,
    pub pi: PiStatus,
    pub laptop: LaptopStatus,
    pub pairing: PairingStatus,
    #[serde(default)]
    pub updates_pending: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_game: Option<String>,
    #[serde(default)]
    pub unresolved_alerts: u64,
    #[serde(default)]
    pub notes: Vec<String>,
    pub checked_at: String,
}

/// Estado de la UI que se persiste entre arranques (pestaña, filtro, cursor de
/// biblioteca y cursor de avisos).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UiState {
    #[serde(default = "default_tab")]
    pub tab: String,
    #[serde(default = "default_filter")]
    pub filter: String,
    #[serde(default)]
    pub selected_game_id: Option<u64>,
    #[serde(default)]
    pub alert_cursor: u64,
}

fn default_tab() -> String {
    "library".to_string()
}

fn default_filter() -> String {
    "all".to_string()
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            tab: default_tab(),
            filter: default_filter(),
            selected_game_id: None,
            alert_cursor: 0,
        }
    }
}

impl UiState {
    pub fn normalized(&self) -> Self {
        let tab = match self.tab.as_str() {
            "library" | "alerts" | "control" => self.tab.as_str(),
            _ => "library",
        };
        let filter = match self.filter.as_str() {
            "all" | "console" | "laptop" => self.filter.as_str(),
            _ => "all",
        };
        Self {
            tab: tab.to_string(),
            filter: filter.to_string(),
            selected_game_id: self.selected_game_id,
            alert_cursor: self.alert_cursor,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameAddArgs {
    pub name: String,
    pub system: String,
    #[serde(default)]
    pub system_short: Option<String>,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
}

/// Configuración del panel (panel/config.json, editable por s7; sin secretos).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_host")]
    pub pi_host: String,
    #[serde(default = "default_user")]
    pub pi_user: String,
    #[serde(default)]
    pub mock: bool,
}

fn default_host() -> String {
    "pi".to_string()
}

fn default_user() -> String {
    "emustream".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            pi_host: default_host(),
            pi_user: default_user(),
            mock: false,
        }
    }
}

/// Error de un comando con código ASCII para el frontend y mensaje en español.
#[derive(Debug, Clone, Serialize)]
pub struct AppError {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub retryable: bool,
}

impl AppError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            retryable: false,
        }
    }

    pub fn validation_error(message: impl Into<String>) -> Self {
        Self::new("validation_error", message)
    }

    pub fn not_paired() -> Self {
        Self::new(
            "not_paired",
            "La consola no está emparejada con este PC. Empareja antes de dar órdenes.",
        )
    }

    pub fn dependency_unavailable(detail: impl Into<String>) -> Self {
        Self::new("dependency_unavailable", detail)
    }

    pub fn ssh_unreachable(detail: impl Into<String>) -> Self {
        Self::new("ssh_unreachable", detail)
    }

    pub fn phase5(message: impl Into<String>) -> Self {
        Self::new("phase5_disabled", message)
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

/// Resultado común de los comandos Tauri.
pub type CmdResult<T> = Result<T, AppError>;

/// Convierte un JSON de error de `emustreamctl` en `AppError`.
pub fn error_from_envelope(v: &serde_json::Value) -> AppError {
    let code = v
        .get("error")
        .and_then(|e| e.get("code"))
        .and_then(|c| c.as_str())
        .unwrap_or("internal_error")
        .to_string();
    let message = v
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
        .unwrap_or("El servicio devolvió un error sin detalle.")
        .to_string();
    let retryable = v
        .get("error")
        .and_then(|e| e.get("retryable"))
        .and_then(|r| r.as_bool())
        .unwrap_or(false);
    AppError {
        code,
        message,
        retryable,
    }
}

/// Traduce códigos de salida de `emustreamctl` a errores del panel (PROTOCOL.md).
pub fn error_from_exit(code: i32, stderr: &str) -> AppError {
    let detail = stderr.trim();
    let detail = if detail.is_empty() {
        "sin detalle en stderr".to_string()
    } else {
        detail.to_string()
    };
    match code {
        2 => AppError::new("usage_error", format!("uso incorrecto: {detail}")),
        3 => AppError::not_paired(),
        4 => AppError::dependency_unavailable(format!(
            "dependencia no disponible: {detail}"
        )),
        5 => AppError::new(
            "state_conflict",
            format!("conflicto de estado: {detail}"),
        ),
        6 => AppError::validation_error(format!("datos inválidos: {detail}")),
        70 => AppError::new("internal_error", format!("error interno: {detail}")),
        other => AppError::new(
            "ssh_error",
            format!("emustreamctl salió con código {other}: {detail}"),
        ),
    }
}