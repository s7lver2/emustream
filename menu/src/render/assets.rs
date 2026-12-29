//! Carátulas y fuentes cargadas una sola vez (presupuesto de RAM del Pi).
//!
//! Las carátulas de `proto/games.json` son PNG RGBA de 176x236, pero el loader
//! acepta cualquier tamaño y lo recorta/escala al dibujar.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::core::game::Library;

use super::text::FontSet;

pub struct Cover {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

pub struct Assets {
    pub fonts: FontSet,
    covers: HashMap<u32, Cover>,
}

impl Assets {
    pub fn load(assets_root: &Path, library: &Library) -> Result<Self, String> {
        let fonts = FontSet::load(assets_root)?;
        let mut covers = HashMap::new();
        for game in library.games() {
            let path = resolve_cover(assets_root, &game.cover);
            match load_cover(&path) {
                Ok(cover) => {
                    covers.insert(game.id, cover);
                }
                Err(err) => {
                    // Una carátula ausente no debe impedir arrancar el menú:
                    // se dibuja un marcador con el nombre.
                    eprintln!(
                        "aviso: carátula {} no se pudo cargar: {err}",
                        path.display()
                    );
                }
            }
        }
        Ok(Self { fonts, covers })
    }

    pub fn cover(&self, id: u32) -> Option<&Cover> {
        self.covers.get(&id)
    }
}

fn resolve_cover(root: &Path, cover: &str) -> PathBuf {
    let path = Path::new(cover);
    if path.is_absolute() {
        return path.to_path_buf();
    }
    let file = path.file_name().unwrap_or_default();
    let candidates: Vec<PathBuf> = if cover.starts_with("assets/") {
        vec![root.join(cover), root.join("covers").join(file)]
    } else {
        vec![
            root.join(cover),
            root.join("assets").join(cover),
            root.join("covers").join(file),
        ]
    };
    for candidate in &candidates {
        if candidate.exists() {
            return candidate.clone();
        }
    }
    root.join(cover)
}

fn load_cover(path: &Path) -> Result<Cover, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{e}"))?;
    let image = image::load_from_memory(&bytes).map_err(|e| format!("PNG inválido: {e}"))?;
    let rgba = image.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok(Cover {
        rgba: rgba.into_raw(),
        w,
        h,
    })
}
