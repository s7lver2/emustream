//! Backend mock persistente (`panel/data/mock_state.json`), usado cuando no hay Pi
//! accesible o con `EMUSTREAM_MOCK=1`. Nunca se marca como real: toda respuesta de
//! esta capa lleva `demo: true` / `mode: "mock"` y la UI muestra la etiqueta DEMO.
//!
//! Los 12 juegos sembrados salen de `proto/games.json` (datos de ejemplo, sin ROMs).

use crate::model::{
    AlertsPage, AppError, Config, ControlResult, Game, GameAddArgs, GameRemoval, LaptopStatus,
    PairingCode, PairingStatus, PiStatus, Source, Status, SshTerminalResult, WakeResult,
};
use chrono::{Duration, Local};
use rand::{Rng, RngCore};
use base64::Engine;
use sha2::{Digest, Sha256};
use serde::Deserialize;
use std::path::Path;
use std::str::FromStr;

const PROTO_GAMES: &str = include_str!("../../../proto/games.json");
const MOCK_VERSION: u32 = 1;

#[derive(Debug, Deserialize)]
struct ProtoGames {
    #[serde(default)]
    games: Vec<ProtoGame>,
}

#[derive(Debug, Deserialize)]
struct ProtoGame {
    id: u64,
    name: String,
    system: String,
    #[serde(default)]
    system_short: Option<String>,
    #[serde(default)]
    source: String,
    #[serde(default)]
    emulator: Option<String>,
    #[serde(default)]
    cover: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    enabled: Option<bool>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Pairing {
    pub paired: bool,
    pub fingerprint: String,
    #[serde(default)]
    pub public_key_b64: String,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub code_expires_at: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MockState {
    pub version: u32,
    pub demo: bool,
    pub games: Vec<Game>,
    pub alerts: Vec<crate::model::Alert>,
    pub pairing: Pairing,
    pub laptop_reachable: bool,
    pub wake_attempts: u64,
    pub next_game_id: u64,
    pub updated_at: String,
    #[serde(skip)]
    pub path: String,
}

fn now_rfc3339() -> String {
    Local::now().to_rfc3339()
}

fn demo_keypair() -> (String, String) {
    // Clave ed25519 de demostración, generada en ejecución (no se guarda en el repo).
    let mut rng = rand::rngs::OsRng;
    let mut secret = ed25519_dalek::SecretKey::default();
    rng.fill_bytes(&mut secret);
    let signing = ed25519_dalek::SigningKey::from_bytes(&secret);
    let verifying = signing.verifying_key();
    let raw = verifying.to_bytes();
    let digest = Sha256::digest(raw);
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    (base64::engine::general_purpose::STANDARD.encode(raw), format!("SHA256:{hex}"))
}

fn seed_games() -> Vec<Game> {
    let parsed: ProtoGames = serde_json::from_str(PROTO_GAMES).unwrap_or_else(|e| {
        panic!("proto/games.json inválido: {e}");
    });
    parsed
        .games
        .into_iter()
        .map(|g| {
            let system_short = g.system_short.unwrap_or_else(|| g.system.to_uppercase());
            Game {
            id: g.id,
            name: g.name,
            system: g.system,
            system_short,
            source: Source::from_str(&g.source).unwrap_or(Source::Console),
            emulator: g.emulator,
            cover: g.cover,
            path: g.path,
            enabled: g.enabled.unwrap_or(true),
            added_at: None,
        }
        })
        .collect()
}

fn seed_alert(now: chrono::DateTime<Local>) -> crate::model::Alert {
    let created = now - Duration::minutes(4);
    let entry = |offset_secs: i64, text: &str| crate::model::TimelineEntry {
        at: (created - Duration::seconds(offset_secs)).to_rfc3339(),
        text: text.to_string(),
    };
    crate::model::Alert {
        id: 1,
        created_at: created.to_rfc3339(),
        game_id: Some(7),
        game_name: "Reino Abierto".to_string(),
        kind: "laptop_unreachable".to_string(),
        title: "No encuentro el portátil".to_string(),
        detail: "El portátil no respondió al despertar al abrir «Reino Abierto».".to_string(),
        location: "salón".to_string(),
        timeline: vec![
            entry(8, "El menú intentó abrir «Reino Abierto» y el portátil no respondió."),
            entry(5, "Reintento de despertar (Wake-on-LAN) sin respuesta."),
            entry(2, "Aviso guardado en la cola y enviado al panel de administración."),
            entry(0, "s7 pidió ayuda desde el menú con Y."),
        ],
        resolved: false,
        retryable: true,
        source: Some("demo".to_string()),
    }
}

impl MockState {
    pub fn load(path: &Path) -> Result<MockState, AppError> {
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<MockState>(&text) {
            Ok(mut state) => {
                state.path = path.display().to_string();
                Ok(state)
            }
            Err(e) => {
                // No perdemos la demo por un JSON corrupto: guardamos copia y sembramos.
                let backup = path.with_extension("json.corrupt");
                let _ = std::fs::rename(path, &backup);
                let mut state = seed();
                state.path = path.display().to_string();
                state.save()?;
                eprintln!(
                    "mock_state.json dañado ({e}); copia en {} y semilla regenerada",
                    backup.display()
                );
                Ok(state)
            }
        },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut state = seed();
                state.path = path.display().to_string();
                state.save()?;
                Ok(state)
            }
            Err(e) => Err(AppError::ssh_unreachable(format!(
                "no se pudo leer {}: {e}",
                path.display()
            ))),
        }
    }

    pub fn save(&self) -> Result<(), AppError> {
        let path = Path::new(&self.path);
        let mut clone = self.clone();
        clone.updated_at = now_rfc3339();
        let json = serde_json::to_string_pretty(&clone)
            .map_err(|e| AppError::new("storage_error", format!("no se pudo serializar el mock: {e}")))?;
        std::fs::write(path, json)
            .map_err(|e| AppError::new("storage_error", format!("no se pudo guardar {}: {e}", path.display())))
    }

    pub fn status(&self, config: &Config) -> Status {
        let unresolved = self.alerts.iter().filter(|a| !a.resolved).count() as u64;
        Status {
            ok: true,
            demo: true,
            mode: "mock".to_string(),
            pi: PiStatus {
                online: true,
                hostname: config.pi_host.clone(),
                temp_c: None,
                throttled: false,
                menu_version: Some("1.0.0-demo".to_string()),
            },
            laptop: LaptopStatus {
                reachable: self.laptop_reachable,
                last_check_ms: None,
                note: if self.laptop_reachable {
                    "DEMO: portátil simulado en línea".to_string()
                } else {
                    "DEMO: sin respuesta (estado inicial de la demo)".to_string()
                },
            },
            pairing: PairingStatus {
                paired: self.pairing.paired,
                fingerprint: Some(self.pairing.fingerprint.clone()),
                code_expires_at: self.pairing.code_expires_at.clone(),
                demo: true,
            },
            updates_pending: false,
            current_game: None,
            unresolved_alerts: unresolved,
            notes: vec![
                "DEMO: backend mock persistente en panel/data/mock_state.json (sin SSH).".to_string(),
                "Para conectar la Pi: EMUSTREAM_MOCK=0 con EMUSTREAM_PI_HOST=y el host.".to_string(),
            ],
            checked_at: now_rfc3339(),
        }
    }

    pub fn games_list(&self) -> Vec<Game> {
        let mut games: Vec<Game> = self.games.iter().filter(|g| g.enabled).cloned().collect();
        games.sort_by_key(|g| g.id);
        games
    }

    pub fn game_add(&mut self, args: &GameAddArgs) -> Result<Game, AppError> {
        let name = args.name.trim();
        if name.is_empty() {
            return Err(AppError::validation_error("El nombre del juego es obligatorio."));
        }
        if name.chars().count() > 80 {
            return Err(AppError::validation_error("El nombre no puede pasar de 80 caracteres."));
        }
        let system = args.system.trim();
        if system.is_empty() {
            return Err(AppError::validation_error("El sistema es obligatorio."));
        }
        let source = Source::from_str(&args.source)?;
        let duplicate = self
            .games
            .iter()
            .any(|g| g.enabled && g.name.eq_ignore_ascii_case(name));
        if duplicate {
            return Err(AppError::validation_error(format!(
                "Ya hay un juego llamado «{name}» en la biblioteca."
            )));
        }
        let path = args.path.as_ref().map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
        let cover = args.cover.as_ref().map(|c| c.trim().to_string()).filter(|c| !c.is_empty());
        if let Some(p) = &path {
            if p.chars().count() > 512 {
                return Err(AppError::validation_error("La ruta del juego es demasiado larga."));
            }
        }
        if let Some(c) = &cover {
            if c.chars().count() > 512 {
                return Err(AppError::validation_error("La ruta de la carátula es demasiado larga."));
            }
        }
        let id = self.next_game_id.max(self.games.iter().map(|g| g.id).max().unwrap_or(0) + 1);
        let game = Game {
            id,
            name: name.to_string(),
            system: system.to_string(),
            system_short: args
                .system_short
                .clone()
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|| system.to_uppercase()),
            source,
            emulator: None,
            cover,
            path,
            enabled: true,
            added_at: Some(now_rfc3339()),
        };
        self.next_game_id = id + 1;
        self.games.push(game.clone());
        self.save()?;
        Ok(game)
    }

    pub fn game_remove(&mut self, id: u64) -> Result<GameRemoval, AppError> {
        let before = self.games.len();
        self.games.retain(|g| g.id != id);
        if self.games.len() == before {
            return Err(AppError::new(
                "not_found",
                format!("No hay ningún juego con id {id} en la biblioteca."),
            ));
        }
        self.save()?;
        Ok(GameRemoval { id, removed: true })
    }

    pub fn alerts_list(&self, since: u64) -> AlertsPage {
        let mut alerts: Vec<crate::model::Alert> =
            self.alerts.iter().filter(|a| a.id > since).cloned().collect();
        alerts.sort_by_key(|a| a.id);
        let cursor = self.alerts.iter().map(|a| a.id).max().unwrap_or(since);
        AlertsPage { alerts, cursor }
    }

    pub fn alert_resolve(&mut self, id: u64) -> Result<crate::model::Alert, AppError> {
        let alert = self
            .alerts
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or_else(|| AppError::new("not_found", format!("No hay ningún aviso con id {id}.")))?;
        alert.resolved = true;
        alert.timeline.push(crate::model::TimelineEntry {
            at: now_rfc3339(),
            text: "El panel marcó el aviso como resuelto.".to_string(),
        });
        let snapshot = alert.clone();
        self.save()?;
        Ok(snapshot)
    }

    pub fn laptop_wake(&mut self) -> Result<WakeResult, AppError> {
        self.wake_attempts += 1;
        if self.laptop_reachable {
            return Ok(WakeResult {
                ok: true,
                attempts: self.wake_attempts,
                latency_ms: 12,
                message: "El portátil ya estaba en línea (DEMO).".to_string(),
                demo: true,
            });
        }
        self.laptop_reachable = true;
        self.save()?;
        Ok(WakeResult {
            ok: true,
            attempts: self.wake_attempts,
            latency_ms: 1800,
            message: "DEMO: despertar simulado con éxito (Wake-on-LAN/cable).".to_string(),
            demo: true,
        })
    }

    pub fn open_ssh_terminal(&self, config: &Config) -> SshTerminalResult {
        SshTerminalResult {
            ok: true,
            opened: false,
            command: format!("ssh {}@{}", config.pi_user, config.pi_host),
            demo: true,
            note: "DEMO: no se abre ninguna terminal; en uso real se lanzaría Windows Terminal con ssh."
                .to_string(),
        }
    }

    pub fn take_control(&self) -> ControlResult {
        ControlResult {
            available: false,
            phase: 5,
            message: "El control en directo es fase 5: la vista existe y el comando está deshabilitado hasta entonces."
                .to_string(),
        }
    }

    pub fn pair_status(&self) -> PairingStatus {
        PairingStatus {
            paired: self.pairing.paired,
            fingerprint: Some(self.pairing.fingerprint.clone()),
            code_expires_at: self.pairing.code_expires_at.clone(),
            demo: true,
        }
    }

    pub fn pair_generate(&mut self) -> Result<PairingCode, AppError> {
        let code: String = rand::thread_rng().gen_range(100000..1000000).to_string();
        let expires = (Local::now() + Duration::seconds(120)).to_rfc3339();
        self.pairing.code = Some(code.clone());
        self.pairing.code_expires_at = Some(expires.clone());
        self.save()?;
        Ok(PairingCode {
            code: code.clone(),
            fingerprint: self.pairing.fingerprint.clone(),
            expires_in_s: 120,
            instructions: format!(
                "Pega este código en la Raspberry (s7) y aprueba el emparejamiento:\n  emustreamctl pair approve --code {code}\nVence en 120 s. No lo reenvíes por canales abiertos."
            ),
        })
    }

    pub fn pair_approve(&mut self, code: &str) -> Result<PairingStatus, AppError> {
        if self.pairing.paired {
            return Ok(self.pair_status());
        }
        let expected = self.pairing.code.as_deref().unwrap_or("");
        let expired = self
            .pairing
            .code_expires_at
            .as_deref()
            .map(|exp| {
                chrono::DateTime::parse_from_rfc3339(exp)
                    .map(|t| t < chrono::Utc::now())
                    .unwrap_or(true)
            })
            .unwrap_or(true);
        if expected.is_empty() || expired || !constant_time_eq(code.trim(), expected) {
            return Err(AppError::validation_error(
                "Código inválido o caducado. Genera uno nuevo desde el panel.",
            ));
        }
        self.pairing.paired = true;
        self.pairing.code = None;
        self.pairing.code_expires_at = None;
        self.save()?;
        Ok(self.pair_status())
    }

}

fn seed() -> MockState {
    let now = Local::now();
    let (public_key_b64, fingerprint) = demo_keypair();
    MockState {
        version: MOCK_VERSION,
        demo: true,
        games: seed_games(),
        alerts: vec![seed_alert(now)],
        pairing: Pairing {
            paired: false,
            fingerprint,
            public_key_b64,
            code: None,
            code_expires_at: None,
        },
        laptop_reachable: false,
        wake_attempts: 0,
        next_game_id: 13,
        updated_at: now.to_rfc3339(),
        path: String::new(),
    }
}

/// Comparación en tiempo constante para el código de emparejamiento.
fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.bytes().zip(b.bytes()) {
        diff |= x ^ y;
    }
    diff == 0
}