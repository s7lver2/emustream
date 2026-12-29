//! Semilla de la biblioteca: los 12 juegos ficticios de `proto/games.json`.
//!
//! No incluyen ROMs ni BIOS (la imagen no distribuye licencias). Los datos son
//! de ejemplo para diseño y pruebas. La fuente canónica es `proto/games.json`;
//! `seed_matches_proto` verifica que esta copia siga coincidiendo.

use crate::util::now_rfc3339;
use serde::{Deserialize, Serialize};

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
}

impl std::str::FromStr for Source {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "console" | "consola" | "raspberry" | "pi" => Ok(Source::Console),
            "laptop" | "portátil" | "portatil" | "pc" => Ok(Source::Laptop),
            _ => Err(format!(
                "source inválido '{s}' (se espera console o laptop)"
            )),
        }
    }
}

/// Juego completo (metadatos internos, incluidos `system_short` y `emulator`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Game {
    pub id: u32,
    pub name: String,
    pub system: String,
    pub system_short: String,
    pub source: Source,
    pub emulator: String,
    pub cover: String,
    /// Ruta relativa a `data_dir` ("games/<id>.<ext>") o vacía para la semilla.
    pub path: String,
    pub enabled: bool,
    pub added_at: String,
}

impl Game {
    pub fn new_seed(
        id: u32,
        name: &str,
        system: &str,
        short: &str,
        source: Source,
        emulator: &str,
    ) -> Self {
        Self {
            id,
            name: name.to_string(),
            system: system.to_string(),
            system_short: short.to_string(),
            source,
            emulator: emulator.to_string(),
            cover: format!("covers/{id:02}.png"),
            path: String::new(),
            enabled: true,
            added_at: now_rfc3339(),
        }
    }

    /// Representación pública del contrato `games list`.
    pub fn info(&self) -> GameInfo {
        GameInfo {
            id: self.id,
            name: self.name.clone(),
            system: self.system.clone(),
            source: self.source.as_str().to_string(),
            path: self.path.clone(),
            cover: self.cover.clone(),
            added_at: self.added_at.clone(),
            enabled: self.enabled,
        }
    }
}

/// Campos exactos que devuelve `games list` según `docs/PROTOCOL.md`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameInfo {
    pub id: u32,
    pub name: String,
    pub system: String,
    pub source: String,
    pub path: String,
    pub cover: String,
    pub added_at: String,
    pub enabled: bool,
}

/// Biblioteca persistida en `data_dir/library/library.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Library {
    pub version: u32,
    pub games: Vec<Game>,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            version: 1,
            games: Vec::new(),
        }
    }
}

impl Library {
    pub fn get(&self, id: u32) -> Option<&Game> {
        self.games.iter().find(|g| g.id == id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut Game> {
        self.games.iter_mut().find(|g| g.id == id)
    }

    pub fn next_id(&self) -> u32 {
        self.games.iter().map(|g| g.id).max().unwrap_or(0) + 1
    }
}

/// Las 12 entradas de `proto/games.json`, en orden de id.
pub fn seed_games() -> Vec<Game> {
    vec![
        Game::new_seed(
            1,
            "Carrera Turbo",
            "Super Nintendo",
            "SNES",
            Source::Console,
            "RetroArch (Snes9x)",
        ),
        Game::new_seed(
            2,
            "Isla Saltarina",
            "Game Boy Advance",
            "GBA",
            Source::Console,
            "RetroArch (mGBA)",
        ),
        Game::new_seed(
            3,
            "Castillo Lunar",
            "PlayStation",
            "PS1",
            Source::Console,
            "PCSX-ReARMed / RetroArch (PCSX-ReARMed)",
        ),
        Game::new_seed(
            4,
            "Puño de Barrio",
            "Mega Drive",
            "MD",
            Source::Console,
            "RetroArch (Genesis Plus GX)",
        ),
        Game::new_seed(
            5,
            "Mundo Cubo",
            "Nintendo 64",
            "N64",
            Source::Console,
            "RetroArch (Mupen64Plus-Next)",
        ),
        Game::new_seed(
            6,
            "Cueva Cristal",
            "NES",
            "NES",
            Source::Console,
            "RetroArch (FCEUmm)",
        ),
        Game::new_seed(
            7,
            "Reino Abierto",
            "Switch",
            "Switch",
            Source::Laptop,
            "Eden / Proton via Steam (portátil)",
        ),
        Game::new_seed(
            8,
            "Circuito Neón",
            "PC",
            "PC",
            Source::Laptop,
            "Juego nativo/Proton (portátil)",
        ),
        Game::new_seed(
            9,
            "Granja Feliz",
            "PC",
            "PC",
            Source::Laptop,
            "Juego nativo/Proton (portátil)",
        ),
        Game::new_seed(
            10,
            "Héroes en Equipo",
            "Switch",
            "Switch",
            Source::Laptop,
            "Eden / Proton via Steam (portátil)",
        ),
        Game::new_seed(
            11,
            "Fondo del Mar",
            "PC",
            "PC",
            Source::Laptop,
            "Juego nativo/Proton (portátil)",
        ),
        Game::new_seed(
            12,
            "Tren Nocturno",
            "PC",
            "PC",
            Source::Laptop,
            "Juego nativo/Proton (portátil)",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_has_twelve_games() {
        let seeds = seed_games();
        assert_eq!(seeds.len(), 12);
        let ids: Vec<u32> = seeds.iter().map(|g| g.id).collect();
        assert_eq!(ids, (1..=12).collect::<Vec<_>>());
    }

    #[test]
    fn seed_matches_proto_json() {
        let proto = env!("CARGO_MANIFEST_DIR")
            .replace('\\', "/")
            .replace("/service/src", "/proto/games.json");
        let text = match std::fs::read_to_string(&proto) {
            Ok(t) => t,
            Err(_) => {
                // El archivo compartido es opcional para compilación aislada.
                eprintln!("proto/games.json no encontrado: {proto}");
                return;
            }
        };
        let parsed: serde_json::Value =
            serde_json::from_str(&text).expect("proto/games.json inválido");
        let entries = parsed["games"].as_array().expect("sin lista games");
        assert_eq!(entries.len(), 12);
        let seeds = seed_games();
        for (entry, game) in entries.iter().zip(seeds.iter()) {
            assert_eq!(entry["id"].as_u64().unwrap(), game.id as u64);
            assert_eq!(entry["name"].as_str().unwrap(), game.name);
            assert_eq!(entry["system"].as_str().unwrap(), game.system);
            assert_eq!(entry["source"].as_str().unwrap(), game.source.as_str());
            assert_eq!(entry["system_short"].as_str().unwrap(), game.system_short);
        }
    }

    #[test]
    fn source_parsing() {
        assert_eq!("laptop".parse::<Source>().unwrap(), Source::Laptop);
        assert_eq!("CONSOLE".parse::<Source>().unwrap(), Source::Console);
        assert!("tv".parse::<Source>().is_err());
    }
}
