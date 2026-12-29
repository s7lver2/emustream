//! Configuración `/etc/emustream/config.toml` (o `--config` / `--root` en pruebas).
//!
//! Es una estructura con valores por defecto: una config mínima es válida.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{EmuError, Result};
use crate::util::atomic_write;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub pi: Pi,
    pub panel: Panel,
    pub audio: Audio,
    pub laptop: Laptop,
    pub backup: Backup,
    pub update: Update,
    pub emulator: Emulator,
    pub network: Network,
    pub power: Power,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            pi: Pi::default(),
            panel: Panel::default(),
            audio: Audio::default(),
            laptop: Laptop::default(),
            backup: Backup::default(),
            update: Update::default(),
            emulator: Emulator::default(),
            network: Network::default(),
            power: Power::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Pi {
    pub hostname: String,
    pub user: String,
    pub data_dir: String,
    pub menu_version: String,
}

impl Default for Pi {
    fn default() -> Self {
        Self {
            hostname: "raspberrypi".to_string(),
            user: "emustream".to_string(),
            data_dir: "/var/lib/emustream".to_string(),
            menu_version: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Panel {
    pub admin_pc: String,
    pub backup_uri: String,
    pub wake_timeout_s: u64,
    pub update_channel: String,
    pub ssh_key: String,
    pub ssh_program: String,
    pub ssh_user: String,
    pub ssh_port: u16,
    pub add_command: String,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            admin_pc: String::new(),
            backup_uri: String::new(),
            wake_timeout_s: 60,
            update_channel: "stable".to_string(),
            ssh_key: "~/.ssh/id_ed25519".to_string(),
            ssh_program: "ssh".to_string(),
            ssh_user: "emustream".to_string(),
            ssh_port: 22,
            add_command: "emustream-panel alert add --json".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Audio {
    pub backend: String,
    pub volume_pct: u8,
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            backend: "hdmi".to_string(),
            volume_pct: 60,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Laptop {
    pub hostname: String,
    pub host: String,
    pub user: String,
    pub mac: String,
    pub interface: String,
    pub ssh_port: u16,
    pub verify_port: u16,
    pub wake_timeout_s: u64,
}

impl Default for Laptop {
    fn default() -> Self {
        Self {
            hostname: String::new(),
            host: String::new(),
            user: "emustream".to_string(),
            mac: String::new(),
            interface: "eth0".to_string(),
            ssh_port: 22,
            verify_port: 22,
            wake_timeout_s: 60,
        }
    }
}

impl Laptop {
    pub fn address(&self) -> String {
        if !self.host.is_empty() {
            self.host.clone()
        } else {
            self.hostname.clone()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Backup {
    /// Programa usado para el transporte. Si está vacío se resuelve smbclient/ssh/scp/rsync.
    pub program: String,
    pub username: String,
    pub password: String,
    pub keep: u32,
}

impl Default for Backup {
    fn default() -> Self {
        Self {
            program: String::new(),
            username: String::new(),
            password: String::new(),
            keep: 3,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Update {
    pub manifest: String,
    pub keep_releases: u32,
    pub channel: String,
}

impl Default for Update {
    fn default() -> Self {
        Self {
            manifest: String::new(),
            keep_releases: 3,
            channel: "stable".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Emulator {
    pub program: String,
    pub args: Vec<String>,
}

impl Default for Emulator {
    fn default() -> Self {
        Self {
            program: "retroarch".to_string(),
            args: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Network {
    pub method: String,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            method: "udp".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Power {
    /// Programa para apagar/reiniciar (por defecto systemctl).
    pub program: String,
    pub shutdown_args: Vec<String>,
    pub reboot_args: Vec<String>,
    /// Seguridad: no apagar/reiniciar con una partida activa salvo --force.
    pub allow_running_game: bool,
}

impl Default for Power {
    fn default() -> Self {
        Self {
            program: "systemctl".to_string(),
            shutdown_args: vec!["poweroff".to_string()],
            reboot_args: vec!["reboot".to_string()],
            allow_running_game: false,
        }
    }
}

pub struct Paths {
    pub root: Option<PathBuf>,
    pub config_path: PathBuf,
    pub config: Config,
    pub data_dir: PathBuf,
    pub bin_path: PathBuf,
}

impl Paths {
    pub fn load(root: Option<PathBuf>, config_arg: Option<PathBuf>) -> Result<Self> {
        let root_abs = root.map(|r| {
            if r.is_absolute() {
                r
            } else {
                std::env::current_dir()
                    .unwrap_or_else(|_| PathBuf::from("."))
                    .join(r)
            }
        });

        let config_path = match &config_arg {
            Some(p) => {
                if p.is_absolute() || root_abs.is_none() {
                    p.clone()
                } else {
                    root_abs.as_ref().unwrap().join(p)
                }
            }
            None => match &root_abs {
                Some(r) => r.join("etc/emustream/config.toml"),
                None => PathBuf::from("/etc/emustream/config.toml"),
            },
        };

        let explicit_config = config_arg.is_some();
        let text = match std::fs::read_to_string(&config_path) {
            Ok(t) => t,
            Err(e) if explicit_config || root_abs.is_some() => {
                return Err(EmuError::internal(format!(
                    "no se pudo leer la configuración {} ({})",
                    config_path.display(),
                    e
                )));
            }
            Err(_) => String::new(),
        };

        let config: Config = if text.trim().is_empty() {
            Config::default()
        } else {
            toml::from_str(&text).map_err(|e| {
                EmuError::internal(format!(
                    "configuración inválida en {}: {}",
                    config_path.display(),
                    e
                ))
            })?
        };

        let data_dir = match &root_abs {
            Some(r) => {
                let p = Path::new(&config.pi.data_dir);
                let s = p.to_string_lossy();
                if s.starts_with('/') {
                    r.join(s.trim_start_matches('/'))
                } else if Path::new(s.as_ref()).is_absolute() {
                    // Ruta absoluta de Windows: se conserva (el --root es de pruebas).
                    p.to_path_buf()
                } else {
                    r.join(p)
                }
            }
            None => PathBuf::from(&config.pi.data_dir),
        };

        let bin_path = match &root_abs {
            Some(r) => r.join("usr/local/bin/emustreamctl"),
            None => PathBuf::from("/usr/local/bin/emustreamctl"),
        };

        Ok(Self {
            root: root_abs,
            config_path,
            config,
            data_dir,
            bin_path,
        })
    }

    pub fn library_dir(&self) -> PathBuf {
        self.data_dir.join("library")
    }

    pub fn library_file(&self) -> PathBuf {
        self.library_dir().join("library.json")
    }

    pub fn covers_dir(&self) -> PathBuf {
        self.data_dir.join("covers")
    }

    pub fn saves_root(&self) -> PathBuf {
        self.data_dir.join("saves")
    }

    pub fn queue_dir(&self) -> PathBuf {
        self.data_dir.join("queue")
    }

    pub fn sent_dir(&self) -> PathBuf {
        self.data_dir.join("sent")
    }

    pub fn updates_dir(&self) -> PathBuf {
        self.data_dir.join("updates")
    }

    pub fn releases_dir(&self) -> PathBuf {
        self.updates_dir().join("releases")
    }

    pub fn staging_dir(&self) -> PathBuf {
        self.updates_dir().join("staging")
    }

    pub fn current_release_file(&self) -> PathBuf {
        self.updates_dir().join("current")
    }

    pub fn previous_release_file(&self) -> PathBuf {
        self.updates_dir().join("previous")
    }

    pub fn pairing_dir(&self) -> PathBuf {
        self.data_dir.join("pairing")
    }

    pub fn pairing_file(&self) -> PathBuf {
        self.pairing_dir().join("pairing.json")
    }

    pub fn state_file(&self) -> PathBuf {
        self.data_dir.join("state.json")
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            self.data_dir.as_path(),
            self.library_dir().as_path(),
            self.covers_dir().as_path(),
            self.saves_root().as_path(),
            self.queue_dir().as_path(),
            self.sent_dir().as_path(),
            self.updates_dir().as_path(),
            self.releases_dir().as_path(),
            self.pairing_dir().as_path(),
        ] {
            std::fs::create_dir_all(dir).map_err(|e| {
                EmuError::internal(format!("no se pudo crear {}: {}", dir.display(), e))
            })?;
        }
        Ok(())
    }

    /// Guarda el estado compartido de ejecución/versión de forma atómica.
    pub fn save_state<T: Serialize>(&self, value: &T) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(value)
            .map_err(|e| EmuError::internal(format!("no se pudo serializar el estado: {e}")))?;
        atomic_write(&self.state_file(), &bytes, Some(0o600)).map_err(|e| {
            EmuError::internal(format!(
                "no se pudo escribir {}: {}",
                self.state_file().display(),
                e
            ))
        })
    }

    pub fn load_state<T: serde::de::DeserializeOwned>(&self) -> Result<Option<T>> {
        match std::fs::read_to_string(self.state_file()) {
            Ok(text) => serde_json::from_str(&text).map(Some).map_err(|e| {
                EmuError::internal(format!(
                    "estado inválido en {}: {e}",
                    self.state_file().display()
                ))
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(EmuError::internal(format!(
                "no se pudo leer {}: {e}",
                self.state_file().display()
            ))),
        }
    }
}

/// Escribe un archivo pequeño con permiso estricto (usado por estado sensible).
pub fn write_private(path: &Path, contents: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            EmuError::internal(format!("no se pudo crear {}: {}", parent.display(), e))
        })?;
    }
    atomic_write(path, contents, Some(0o600))
        .map_err(|e| EmuError::internal(format!("no se pudo escribir {}: {}", path.display(), e)))
}

pub fn write_public(path: &Path, contents: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            EmuError::internal(format!("no se pudo crear {}: {}", parent.display(), e))
        })?;
    }
    atomic_write(path, contents, Some(0o644))
        .map_err(|e| EmuError::internal(format!("no se pudo escribir {}: {}", path.display(), e)))
}

/// Copia un archivo preservando el contenido; falla si el origen no existe.
pub fn copy_file(src: &Path, dst: &Path) -> Result<u64> {
    let bytes = std::fs::read(src)
        .map_err(|e| EmuError::validation(format!("no se pudo leer {}: {e}", src.display())))?;
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            EmuError::internal(format!("no se pudo crear {}: {}", parent.display(), e))
        })?;
    }
    std::fs::write(dst, &bytes)
        .map_err(|e| EmuError::internal(format!("no se pudo escribir {}: {}", dst.display(), e)))?;
    Ok(bytes.len() as u64)
}

pub fn is_within(parent: &Path, child: &Path) -> bool {
    match (std::fs::canonicalize(parent), std::fs::canonicalize(child)) {
        (Ok(p), Ok(c)) => c.starts_with(p),
        _ => {
            // Si algo no existe, comparación lexical normalizada.
            let norm = |p: &Path| {
                p.components()
                    .filter_map(|c| match c {
                        std::path::Component::CurDir => None,
                        std::path::Component::Normal(s) => Some(s.to_os_string()),
                        _ => Some(c.as_os_str().to_os_string()),
                    })
                    .collect::<std::path::PathBuf>()
            };
            norm(child).starts_with(norm(parent))
        }
    }
}

/// Comprueba que una operación no toca rutas protegidas (guardados/biblioteca/config).
pub fn assert_not_protected(candidate: &Path, protected: &[PathBuf]) -> Result<()> {
    for p in protected {
        if is_within(p, candidate) {
            return Err(EmuError::conflict(format!(
                "operación bloqueada: {} está dentro de la ruta protegida {}",
                candidate.display(),
                p.display()
            )));
        }
    }
    Ok(())
}

pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T, private: bool) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| EmuError::internal(format!("no se pudo serializar JSON: {e}")))?;
    let mode = if private { Some(0o600) } else { Some(0o644) };
    atomic_write(path, &bytes, mode)
        .map_err(|e| EmuError::internal(format!("no se pudo escribir {}: {}", path.display(), e)))
}
