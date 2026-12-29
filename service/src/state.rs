//! Estado de ejecución y versión compartido (`data_dir/state.json`).
//!
//! El menú y el CLI comparten este archivo: qué juego está activo y desde cuándo.

use serde::{Deserialize, Serialize};

use crate::error::{EmuError, Result};
use crate::util::{atomic_write, now_rfc3339};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub current_game: Option<u32>,
    #[serde(default)]
    pub current_launch: Option<Launch>,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub updated_at: String,
}

impl State {
    pub fn load(path: &std::path::Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                if text.trim().is_empty() {
                    return Ok(Self::default());
                }
                serde_json::from_str(&text).map_err(|e| {
                    EmuError::internal(format!("estado inválido en {}: {e}", path.display()))
                })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(EmuError::internal(format!(
                "no se pudo leer {}: {e}",
                path.display()
            ))),
        }
    }

    pub fn save(&self, path: &std::path::Path) -> Result<()> {
        let mut value = self.clone();
        value.updated_at = now_rfc3339();
        let bytes = serde_json::to_vec_pretty(&value)
            .map_err(|e| EmuError::internal(format!("no se pudo serializar el estado: {e}")))?;
        atomic_write(path, &bytes, Some(0o600))
            .map_err(|e| EmuError::internal(format!("no se pudo escribir {}: {e}", path.display())))
    }

    pub fn is_running(&self) -> bool {
        self.current_game.is_some()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Launch {
    pub launch_id: String,
    pub game_id: u32,
    pub source: String,
    pub started_at: String,
    /// PID del emulador cuando se pudo lanzar; `None` si se preparó solo.
    pub emulator_pid: Option<u32>,
    /// "console" o "laptop": qué se hizo antes de entregar la consola.
    pub mode: String,
}
