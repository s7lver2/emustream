//! Contrato con `emustreamctl` (PROTOCOL.md).
//!
//! `Demo` reproduce los caminos sin hardware y escribe la cola local cuando el
//! PC no está disponible. `Real` ejecuta el binario en localhost y parsea una
//! línea JSON; los errores esperados llegan con código de salida != 0.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::core::sanitize::sanitize_logs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemoMode {
    /// Todo funciona.
    Ok,
    /// El portátil no responde (solo juegos de portátil).
    LaptopOff,
    /// Fallo genérico de lanzamiento.
    Failure,
    /// El PC no está disponible: los avisos se encolan.
    Offline,
}

impl DemoMode {
    pub fn label(self) -> &'static str {
        match self {
            DemoMode::Ok => "ok",
            DemoMode::LaptopOff => "laptop-off",
            DemoMode::Failure => "failure",
            DemoMode::Offline => "offline",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Demo {
    pub mode: DemoMode,
    pub calls: Vec<String>,
}

impl Default for Demo {
    fn default() -> Self {
        Self {
            mode: DemoMode::Ok,
            calls: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CtlError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

impl CtlError {
    pub fn new(code: &str, message: &str, retryable: bool) -> Self {
        Self {
            code: code.to_string(),
            message: message.to_string(),
            retryable,
        }
    }
}

impl std::fmt::Display for CtlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.message, self.code)
    }
}

#[derive(Debug, Clone, Default)]
pub struct SaveInfo {
    pub count: u32,
    pub last_label: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AlertDraft {
    pub game_id: u32,
    pub game_name: String,
    pub kind: String,
    pub message: String,
    pub logs: String,
}

impl AlertDraft {
    pub fn new(game_id: u32, game_name: String, kind: &str, message: String, logs: String) -> Self {
        Self {
            game_id,
            game_name,
            kind: kind.to_string(),
            message,
            logs,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct QueuedAlert {
    pub ts: String,
    pub game_id: u32,
    pub game_name: String,
    pub kind: String,
    pub message: String,
    pub logs: String,
    pub retries: u32,
}

impl From<&AlertDraft> for QueuedAlert {
    fn from(draft: &AlertDraft) -> Self {
        Self {
            ts: iso_now(),
            game_id: draft.game_id,
            game_name: draft.game_name.clone(),
            kind: draft.kind.clone(),
            message: draft.message.clone(),
            logs: draft.logs.clone(),
            retries: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Backend {
    Demo(Demo),
    Real { ctl: PathBuf },
}

impl Backend {
    pub fn demo(mode: DemoMode) -> Self {
        Backend::Demo(Demo {
            mode,
            calls: Vec::new(),
        })
    }

    pub fn real(ctl: impl Into<PathBuf>) -> Self {
        Backend::Real { ctl: ctl.into() }
    }

    pub fn demo_calls(&self) -> Option<&Vec<String>> {
        match self {
            Backend::Demo(demo) => Some(&demo.calls),
            Backend::Real { .. } => None,
        }
    }

    pub fn launch(&mut self, game_id: u32, laptop: bool) -> Result<String, CtlError> {
        match self {
            Backend::Demo(demo) => {
                demo.calls.push(format!(
                    "launch:{game_id}:{}",
                    if laptop { "laptop" } else { "console" }
                ));
                match demo.mode {
                    DemoMode::Ok => Ok(format!("launch-{game_id}")),
                    DemoMode::LaptopOff if laptop => Err(CtlError::new(
                        "laptop_unreachable",
                        "El portátil no respondió. Comprueba que está encendido y con carga.",
                        true,
                    )),
                    DemoMode::Failure => Err(CtlError::new(
                        "emulator_unavailable",
                        "No se pudo abrir el juego. El emulador no está disponible.",
                        false,
                    )),
                    DemoMode::Offline | DemoMode::LaptopOff => Ok(format!("launch-{game_id}")),
                }
            }
            Backend::Real { ctl } => {
                let game = game_id.to_string();
                let out = run_json(ctl, &["launch", "--game", game.as_str(), "--json"])?;
                Ok(out
                    .pointer("/data/launch_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("launched")
                    .to_string())
            }
        }
    }

    pub fn saves_list(&mut self, game_id: u32) -> Result<SaveInfo, CtlError> {
        match self {
            Backend::Demo(demo) => {
                demo.calls.push(format!("saves:list:{game_id}"));
                Ok(SaveInfo {
                    count: 2,
                    last_label: Some("Manual 13:10".to_string()),
                })
            }
            Backend::Real { ctl } => {
                let game = game_id.to_string();
                let out = run_json(ctl, &["saves", "list", "--game", game.as_str(), "--json"])?;
                let data = out.get("data").cloned().unwrap_or(out);
                let saves = data.get("saves").cloned().unwrap_or(data.clone());
                let arr = if saves.is_array() {
                    saves.as_array().cloned().unwrap_or_default()
                } else {
                    Vec::new()
                };
                let count = arr.len() as u32;
                let last = arr
                    .last()
                    .and_then(|s| {
                        s.get("label")
                            .or_else(|| s.get("name"))
                            .or_else(|| s.get("created_at"))
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                    })
                    .or_else(|| {
                        data.get("count")
                            .and_then(|c| c.as_u64())
                            .map(|c| format!("{c} guardados"))
                    });
                Ok(SaveInfo {
                    count,
                    last_label: last,
                })
            }
        }
    }

    pub fn send_alert(&mut self, draft: &AlertDraft) -> Result<String, CtlError> {
        match self {
            Backend::Demo(demo) => {
                demo.calls
                    .push(format!("alert:send:{}:{}", draft.game_id, draft.kind));
                match demo.mode {
                    DemoMode::Offline => Err(CtlError::new(
                        "pc_unreachable",
                        "El PC de administración no está disponible; el aviso queda en cola.",
                        true,
                    )),
                    _ => Ok(format!("alert-{}", draft.game_id)),
                }
            }
            Backend::Real { ctl } => {
                let logs = write_temp_log(&draft.logs);
                let result = run_json(
                    ctl,
                    &[
                        "alerts",
                        "send",
                        "--game",
                        &draft.game_id.to_string(),
                        "--kind",
                        &draft.kind,
                        "--message",
                        &draft.message,
                        "--logs",
                        logs.to_str().unwrap_or(""),
                        "--json",
                    ],
                );
                let _ = std::fs::remove_file(&logs);
                result?;
                Ok("alert-sent".to_string())
            }
        }
    }

    pub fn power_shutdown(&mut self) -> Result<String, CtlError> {
        match self {
            Backend::Demo(demo) => {
                demo.calls.push("power:shutdown".to_string());
                Ok("shutdown".to_string())
            }
            Backend::Real { ctl } => {
                run_json(ctl, &["power", "shutdown", "--json"]).map(|_| "shutdown".to_string())
            }
        }
    }
}

fn run_json(ctl: &Path, args: &[&str]) -> Result<serde_json::Value, CtlError> {
    let output = Command::new(ctl).args(args).output().map_err(|e| {
        CtlError::new(
            "ctl_unavailable",
            &format!("No pude ejecutar {} ({e}).", ctl.display()),
            true,
        )
    })?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let parsed: Option<serde_json::Value> = stdout
        .lines()
        .find_map(|line| serde_json::from_str(line).ok());

    if output.status.success() {
        return parsed.ok_or_else(|| {
            CtlError::new(
                "internal_error",
                "emustreamctl no devolvió un JSON válido.",
                false,
            )
        });
    }

    if let Some(value) = parsed {
        if let Some(error) = value.get("error") {
            let code = error
                .get("code")
                .and_then(|c| c.as_str())
                .unwrap_or("internal_error")
                .to_string();
            let message = error
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Error desconocido.")
                .to_string();
            let retryable = error
                .get("retryable")
                .and_then(|r| r.as_bool())
                .unwrap_or(false);
            return Err(CtlError {
                code,
                message,
                retryable,
            });
        }
    }

    let code = match output.status.code() {
        Some(2) => "usage",
        Some(3) => "not_paired",
        Some(4) => "emulator_unavailable",
        Some(5) => "save_conflict",
        Some(6) => "ctl_unavailable",
        Some(70) => "internal_error",
        _ => "internal_error",
    };
    let detail = if stderr.trim().is_empty() {
        "emustreamctl falló."
    } else {
        stderr.trim()
    };
    Err(CtlError::new(
        code,
        &format!("{detail} (código {})", output.status.code().unwrap_or(-1)),
        matches!(output.status.code(), Some(4) | Some(70)),
    ))
}

fn write_temp_log(logs: &str) -> PathBuf {
    let clean = sanitize_logs(logs).0;
    let name = format!(
        "emustream-alert-{}.txt",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, clean).ok();
    path
}

/// Hora actual en RFC3339 UTC (sin dependencias externas).
pub fn iso_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+00:00",
        y,
        m,
        d,
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Sanitiza el log de un aviso y lo devuelve limpio.
pub fn safe_logs(logs: &str) -> String {
    sanitize_logs(logs).0
}
