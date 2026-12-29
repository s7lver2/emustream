//! Biblioteca de juegos: semilla de 12, lectura/escritura atómica, alta y baja.
//!
//! Reglas del contrato: `games add` valida extensión y ubicación, copia metadatos
//! y carátula a `data_dir/library/` y `data_dir/covers/`; no copia el juego si el
//! origen no está en la partición de datos. `games remove` desactiva/borra la
//! entrada y sus archivos, pero conserva los guardados salvo `--yes`.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::config::{is_within, Paths};
use crate::error::{EmuError, Result};
use crate::seed_games::{seed_games, Game, GameInfo, Library, Source};
use crate::util::{atomic_write, now_rfc3339};

/// Solicitud de alta (sin id: se asigna el libre siguiente).
#[derive(Debug, Clone)]
pub struct NewGame {
    pub name: String,
    pub system: String,
    pub source: Source,
    /// Ruta del ejecutable/ROM en la partición de datos.
    pub path: Option<PathBuf>,
    /// Carátula opcional.
    pub cover: Option<PathBuf>,
    pub enabled: bool,
}

/// Resultado de una baja.
#[derive(Debug, Clone, Serialize)]
pub struct RemoveResult {
    pub id: u32,
    pub name: String,
    pub removed: bool,
    pub deletes_saves: bool,
    pub saves_kept: bool,
    pub saves_dir: String,
}

const MAX_NAME: usize = 80;
const MAX_SYSTEM: usize = 40;

/// Carga la biblioteca, sembrándola la primera vez.
pub fn load(paths: &Paths) -> Result<Library> {
    let file = paths.library_file();
    match std::fs::read_to_string(&file) {
        Ok(text) => {
            if text.trim().is_empty() {
                return seed(paths);
            }
            let lib: Library = serde_json::from_str(&text).map_err(|e| {
                EmuError::internal(format!("biblioteca inválida en {}: {e}", file.display()))
            })?;
            if lib.games.is_empty() && text.trim() != "{}" {
                // Un archivo existente vacío no se reemplaza por la semilla: sería
                // borrar intenciones del usuario.
                return Ok(lib);
            }
            Ok(lib)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => seed(paths),
        Err(e) => Err(EmuError::internal(format!(
            "no se pudo leer la biblioteca {}: {e}",
            file.display()
        ))),
    }
}

fn seed(paths: &Paths) -> Result<Library> {
    let mut lib = Library {
        version: 1,
        games: seed_games(),
    };
    for game in &mut lib.games {
        game.added_at = now_rfc3339();
    }
    save(paths, &lib)?;
    Ok(lib)
}

pub fn save(paths: &Paths, lib: &Library) -> Result<()> {
    let file = paths.library_file();
    let bytes = serde_json::to_vec_pretty(lib)
        .map_err(|e| EmuError::internal(format!("no se pudo serializar la biblioteca: {e}")))?;
    atomic_write(&file, &bytes, Some(0o644))
        .map_err(|e| EmuError::internal(format!("no se pudo escribir {}: {e}", file.display())))
}

pub fn list(paths: &Paths) -> Result<Vec<GameInfo>> {
    Ok(load(paths)?.games.into_iter().map(|g| g.info()).collect())
}

pub fn get(paths: &Paths, id: u32) -> Result<Game> {
    load(paths)?
        .get(id)
        .cloned()
        .ok_or_else(|| EmuError::validation(format!("juego {id} no encontrado en la biblioteca")))
}

/// Valida y añade un juego. Devuelve la entrada pública creada.
pub fn add(paths: &Paths, req: NewGame) -> Result<GameInfo> {
    paths.ensure_dirs()?;
    let name = req.name.trim();
    if name.is_empty() {
        return Err(EmuError::validation(
            "el nombre del juego no puede estar vacío",
        ));
    }
    if name.chars().count() > MAX_NAME {
        return Err(EmuError::validation(format!(
            "el nombre no puede superar {MAX_NAME} caracteres"
        )));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(EmuError::validation(
            "el nombre contiene caracteres de control",
        ));
    }
    let system = req.system.trim();
    if system.is_empty() {
        return Err(EmuError::validation("el sistema es obligatorio"));
    }
    if system.chars().count() > MAX_SYSTEM {
        return Err(EmuError::validation(format!(
            "el sistema no puede superar {MAX_SYSTEM} caracteres"
        )));
    }

    let lib = load(paths)?;
    let id = lib.next_id();
    let ext = req
        .path
        .as_ref()
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| !e.is_empty());

    if let Some(ref src) = req.path {
        if !src.is_file() {
            return Err(EmuError::validation(format!(
                "no existe el archivo de juego: {}",
                src.display()
            )));
        }
        if req.source == Source::Console
            && ext
                .as_deref()
                .map_or(true, |e| !allowed_extension(system, e))
        {
            return Err(EmuError::validation(format!(
                "extensión '.{}' no válida para {}",
                ext.unwrap_or_default(),
                system
            )));
        }
        if !is_data_partition(src, paths) {
            return Err(EmuError::validation(format!(
                "el origen no está en la partición de datos ({} o /games): {}",
                paths.data_dir.display(),
                src.display()
            )));
        }
    }

    let cover_dest = if let Some(ref cover) = req.cover {
        if !cover.is_file() {
            return Err(EmuError::validation(format!(
                "no existe la carátula: {}",
                cover.display()
            )));
        }
        let ext = cover
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_else(|| "png".to_string());
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
            return Err(EmuError::validation(format!(
                "formato de carátula no soportado: .{ext}"
            )));
        }
        let dest = paths.covers_dir().join(format!("{id}.{ext}"));
        crate::config::copy_file(cover, &dest)?;
        format!("covers/{id}.{ext}")
    } else {
        String::new()
    };

    let game_path = if let Some(ref src) = req.path {
        let ext = ext.unwrap_or_else(|| "bin".to_string());
        let dest = paths.library_dir().join(format!("{id}.{ext}"));
        crate::config::copy_file(src, &dest)?;
        format!("games/{id}.{ext}")
    } else {
        String::new()
    };

    let game = Game {
        id,
        name: name.to_string(),
        system: system.to_string(),
        system_short: guess_short(system),
        source: req.source,
        emulator: String::new(),
        cover: cover_dest,
        path: game_path,
        enabled: req.enabled,
        added_at: now_rfc3339(),
    };

    let mut lib = lib;
    lib.games.push(game.clone());
    save(paths, &lib)?;
    Ok(game.info())
}

/// Borra la entrada y sus archivos. Los guardados se conservan salvo `yes`.
pub fn remove(paths: &Paths, id: u32, delete_saves: bool) -> Result<RemoveResult> {
    let mut lib = load(paths)?;
    let game = lib.get(id).cloned().ok_or_else(|| {
        EmuError::validation(format!("juego {id} no encontrado en la biblioteca"))
    })?;

    // No se puede quitar lo que está en ejecución: el estado es compartido.
    if let Ok(state) = crate::state::State::load(&paths.state_file()) {
        if state.current_game == Some(id) {
            return Err(EmuError::conflict(format!(
                "el juego {} está en ejecución; cierra la partida antes de eliminarlo",
                game.name
            )));
        }
    }

    lib.games.retain(|g| g.id != id);
    save(paths, &lib)?;

    // Metadatos y carátula.
    let exts = [
        "nes", "smc", "sfc", "snes", "gba", "gbc", "gb", "gen", "md", "bin", "z64", "n64", "v64",
        "chd", "cue", "pbp", "nsp", "xci",
    ];
    for ext in exts {
        let _ = std::fs::remove_file(paths.library_dir().join(format!("{id}.{ext}")));
    }
    for ext in ["png", "jpg", "jpeg", "webp", "gif"] {
        let _ = std::fs::remove_file(paths.covers_dir().join(format!("{id}.{ext}")));
    }

    let saves_dir = paths.saves_root().join(id.to_string());
    let saves_kept = if delete_saves {
        match std::fs::remove_dir_all(&saves_dir) {
            Ok(()) => false,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => {
                return Err(EmuError::internal(format!(
                    "se eliminó el juego pero no sus guardados: {e}"
                )))
            }
        }
    } else {
        true
    };

    Ok(RemoveResult {
        id,
        name: game.name,
        removed: true,
        deletes_saves: delete_saves,
        saves_kept,
        saves_dir: saves_dir.display().to_string(),
    })
}

/// Extensiones admisibles por sistema (consolas de la fase 1/2).
pub fn allowed_extension(system: &str, ext: &str) -> bool {
    let s = system.to_ascii_lowercase();
    let list: &[&str] = if s.contains("super nintendo") || s.contains("snes") {
        &["snes", "sfc", "smc", "fds"]
    } else if s.contains("game boy advance") || s.contains("gba") {
        &["gba", "gbc", "gb", "win"]
    } else if s.contains("playstation") || s.contains("ps1") {
        &["cue", "bin", "chd", "iso", "pbp"]
    } else if s.contains("mega drive") || s.contains("genesis") || s.contains("md") {
        &["gen", "md", "bin", "sms"]
    } else if s.contains("nintendo 64") || s.contains("n64") {
        &["z64", "n64", "v64", "zip", "rom"]
    } else if s == "nes" || s.contains(" nes") {
        &["nes", "fds", "unif"]
    } else if s.contains("switch") {
        &["nsp", "xci", "zip"]
    } else if s.contains("pc") {
        // Los juegos de PC se lanzan desde el portátil; no se valida extensión local.
        &[]
    } else {
        // Sistema desconocido: se admite cualquier extensión de fichero, pero se
        // exige que el origen esté en la partición de datos.
        &[
            "bin", "rom", "iso", "chd", "zip", "7z", "nes", "smc", "gba", "gen", "z64",
        ]
    };
    list.contains(&ext)
}

fn guess_short(system: &str) -> String {
    let s = system.trim();
    let known = [
        ("Super Nintendo", "SNES"),
        ("Game Boy Advance", "GBA"),
        ("PlayStation", "PS1"),
        ("Mega Drive", "MD"),
        ("Nintendo 64", "N64"),
        ("NES", "NES"),
        ("Switch", "Switch"),
        ("PC", "PC"),
    ];
    for (needle, short) in known {
        if s.eq_ignore_ascii_case(needle) {
            return short.to_string();
        }
    }
    let compact: String = s
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(6)
        .collect::<String>()
        .to_ascii_uppercase();
    if compact.is_empty() {
        "---".to_string()
    } else {
        compact
    }
}

/// ¿Está el origen en la partición de datos (data_dir o /games) o bajo --root?
pub fn is_data_partition(path: &Path, paths: &Paths) -> bool {
    if is_within(&paths.data_dir, path) {
        return true;
    }
    if path.to_string_lossy().starts_with("/games") {
        return true;
    }
    if let Some(root) = &paths.root {
        if path.starts_with(root) {
            return true;
        }
    }
    false
}

/// Escribe un fichero pequeño de configuración derivada (para tests/instalación).
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| EmuError::internal(format!("no se pudo serializar JSON: {e}")))?;
    atomic_write(path, &bytes, Some(0o644))
        .map_err(|e| EmuError::internal(format!("no se pudo escribir {}: {e}", path.display())))
}
