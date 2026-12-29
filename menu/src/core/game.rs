//! Biblioteca de juegos y pestañas.
//!
//! Los datos por defecto se embeben desde `proto/games.json` para que el binario
//! funcione solo; `--games <ruta>` permite cargar otra copia (por ejemplo, una
//! biblioteca real añadida por s7).

use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DEFAULT_GAMES_JSON: &str = include_str!("../../../proto/games.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Console,
    Laptop,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Console => "Raspberry",
            Source::Laptop => "Portátil",
        }
    }

    pub fn is_laptop(self) -> bool {
        matches!(self, Source::Laptop)
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Game {
    pub id: u32,
    pub name: String,
    pub system: String,
    pub system_short: String,
    pub source: Source,
    #[serde(default)]
    pub emulator: String,
    pub cover: String,
    #[serde(default)]
    pub path: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Game {
    pub fn is_laptop(&self) -> bool {
        self.source.is_laptop()
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tab {
    All,
    Classics,
    Portable,
}

impl Tab {
    pub fn label(self) -> &'static str {
        match self {
            Tab::All => "Todos",
            Tab::Classics => "Clásicos",
            Tab::Portable => "Del portátil",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Tab::All => Tab::Classics,
            Tab::Classics => Tab::Portable,
            Tab::Portable => Tab::All,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Tab::All => Tab::Portable,
            Tab::Classics => Tab::All,
            Tab::Portable => Tab::Classics,
        }
    }

    pub fn all(self) -> [Tab; 3] {
        [Tab::All, Tab::Classics, Tab::Portable]
    }
}

#[derive(Debug, Clone, Deserialize)]
struct LibraryFile {
    #[allow(dead_code)]
    version: u32,
    games: Vec<Game>,
}

#[derive(Debug, Clone)]
pub struct Library {
    games: Vec<Game>,
}

impl Library {
    /// Carga y valida un `games.json` con la forma `{ "version": 1, "games": [...] }`.
    pub fn from_json(text: &str) -> Result<Self, String> {
        let file: LibraryFile = serde_json::from_str(text)
            .map_err(|e| format!("JSON inválido en la biblioteca: {e}"))?;
        if file.games.is_empty() {
            return Err("la biblioteca no contiene juegos".to_string());
        }
        for (i, game) in file.games.iter().enumerate() {
            if game.id == 0 {
                return Err(format!("el juego en la posición {i} tiene id 0"));
            }
            if game.name.trim().is_empty() {
                return Err(format!("el juego {} tiene un nombre vacío", game.id));
            }
        }
        let mut seen = std::collections::HashSet::new();
        for game in &file.games {
            if !seen.insert(game.id) {
                return Err(format!("id duplicado: {}", game.id));
            }
        }
        Ok(Self { games: file.games })
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("No pude leer {}: {e}", path.display()))?;
        Self::from_json(&text)
    }

    /// Los 12 juegos de ejemplo embebidos desde `proto/games.json`.
    pub fn embedded() -> Result<Self, String> {
        Self::from_json(DEFAULT_GAMES_JSON)
    }

    pub fn games(&self) -> &[Game] {
        &self.games
    }

    pub fn len(&self) -> usize {
        self.games.len()
    }

    pub fn is_empty(&self) -> bool {
        self.games.is_empty()
    }

    pub fn get(&self, id: u32) -> Option<&Game> {
        self.games.iter().find(|game| game.id == id)
    }

    /// Índices en `self.games` que salen en la pestaña, en orden de retícula.
    pub fn indices(&self, tab: Tab) -> Vec<usize> {
        self.games
            .iter()
            .enumerate()
            .filter(|(_, game)| match tab {
                Tab::All => game.enabled,
                Tab::Classics => game.enabled && !game.is_laptop(),
                Tab::Portable => game.enabled && game.is_laptop(),
            })
            .map(|(i, _)| i)
            .collect()
    }
}
