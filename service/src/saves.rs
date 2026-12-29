//! Guardados: tres copias rotativas (current/prev-1/prev-2), copiar/restaurar y
//! respaldo al PC de administración (nunca al portátil).
//!
//! Contrato: `saves list`, `saves backup`, `saves copy`, `saves restore`.
//! `saves rotate` es el gancho del emulador antes de un guardado nuevo.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::{write_private, Paths};
use crate::error::{EmuError, Result};
use crate::library;
use crate::util::{
    copy_dir, dir_stats, human_bytes, now_epoch, now_rfc3339, run_command, shell_quote, CommandSpec,
};

pub const SLOT_COUNT: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Slot {
    Current,
    Prev1,
    Prev2,
}

impl Slot {
    pub fn as_str(self) -> &'static str {
        match self {
            Slot::Current => "current",
            Slot::Prev1 => "prev-1",
            Slot::Prev2 => "prev-2",
        }
    }

    pub fn parse(value: &str) -> Option<Slot> {
        match value.trim() {
            "current" => Some(Slot::Current),
            "prev-1" | "prev1" => Some(Slot::Prev1),
            "prev-2" | "prev2" => Some(Slot::Prev2),
            _ => None,
        }
    }

    pub fn all() -> [Slot; SLOT_COUNT] {
        [Slot::Current, Slot::Prev1, Slot::Prev2]
    }
}

impl Slot {
    pub fn index(self) -> usize {
        match self {
            Slot::Current => 0,
            Slot::Prev1 => 1,
            Slot::Prev2 => 2,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SlotInfo {
    pub slot: String,
    pub exists: bool,
    pub bytes: u64,
    pub files: u64,
    pub human: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileEntry {
    pub path: String,
    pub size: u64,
    pub human: String,
    pub modified: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RotationPolicy {
    pub copies: usize,
    pub description: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GameSaves {
    pub game_id: u32,
    pub game_name: String,
    pub save_dir: String,
    pub slots: Vec<SlotInfo>,
    pub current_files: Vec<FileEntry>,
    pub media: Vec<FileEntry>,
    pub rotation: RotationPolicy,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CopyResult {
    pub game_id: u32,
    pub from: String,
    pub to: String,
    pub bytes: u64,
    pub files: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RestoreResult {
    pub game_id: u32,
    pub from: String,
    pub restored_to: String,
    pub previous_current_existed: bool,
    pub bytes: u64,
    pub files: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RotationResult {
    pub game_id: u32,
    pub moved: usize,
    pub removed: usize,
    pub slots: Vec<SlotInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub game_id: u32,
    pub dir: PathBuf,
    pub bytes: u64,
    pub files: u64,
    pub slots: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupResult {
    pub game_id: u32,
    pub snapshot_dir: String,
    pub snapshot_bytes: u64,
    pub snapshot_files: u64,
    pub remote_target: String,
    pub remote_mode: String,
    pub remote_ok: bool,
    pub kept_snapshots: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
struct Manifest {
    game_id: u32,
    created_at: String,
    slots: Vec<SlotSnapshot>,
}

#[derive(Debug, Clone, Serialize)]
struct SlotSnapshot {
    slot: String,
    bytes: u64,
    files: u64,
    files_sha256: Vec<FileSha>,
}

#[derive(Debug, Clone, Serialize)]
struct FileSha {
    path: String,
    size: u64,
    sha256: String,
}

pub fn saves_root(paths: &Paths) -> PathBuf {
    paths.saves_root()
}

pub fn game_saves_dir(paths: &Paths, game_id: u32) -> PathBuf {
    saves_root(paths).join(game_id.to_string())
}

pub fn slot_dir(paths: &Paths, game_id: u32, slot: Slot) -> PathBuf {
    game_saves_dir(paths, game_id).join(slot.as_str())
}

fn require_game(paths: &Paths, game_id: u32) -> Result<crate::seed_games::Game> {
    library::get(paths, game_id)
}

fn ensure_saves_dir(paths: &Paths, game_id: u32) -> Result<PathBuf> {
    let dir = game_saves_dir(paths, game_id);
    std::fs::create_dir_all(&dir)
        .map_err(|e| EmuError::internal(format!("no se pudo crear {}: {e}", dir.display())))?;
    Ok(dir)
}

fn slot_info(paths: &Paths, game_id: u32, slot: Slot) -> SlotInfo {
    let dir = slot_dir(paths, game_id, slot);
    let (bytes, files) = dir_stats(&dir);
    SlotInfo {
        slot: slot.as_str().to_string(),
        exists: dir.is_dir(),
        bytes,
        files,
        human: human_bytes(bytes),
    }
}

pub fn inspect(paths: &Paths, game_id: u32) -> Result<GameSaves> {
    let game = require_game(paths, game_id)?;
    ensure_saves_dir(paths, game_id)?;
    let slots: Vec<SlotInfo> = Slot::all()
        .iter()
        .map(|s| slot_info(paths, game_id, *s))
        .collect();

    let current = slot_dir(paths, game_id, Slot::Current);
    let current_files = list_files(&current, 500);
    let media: Vec<FileEntry> = current_files
        .iter()
        .filter(|f| is_media(&f.path))
        .cloned()
        .collect();

    let truncated = current_files.len() >= 500;
    Ok(GameSaves {
        game_id,
        game_name: game.name,
        save_dir: game_saves_dir(paths, game_id).display().to_string(),
        slots,
        current_files,
        media,
        rotation: RotationPolicy {
            copies: SLOT_COUNT,
            description: "current/prev-1/prev-2: la copia más antigua se elimina antes de cada guardado nuevo".to_string(),
        },
        truncated,
    })
}

fn list_files(root: &Path, limit: usize) -> Vec<FileEntry> {
    let mut out = Vec::new();
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    let mut truncated = false;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(path);
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            if out.len() >= limit {
                truncated = true;
                break;
            }
            let rel = path
                .strip_prefix(root)
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| path.display().to_string());
            let modified = std::fs::metadata(&path)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| {
                    chrono::DateTime::from_timestamp(d.as_secs() as i64, 0)
                        .map(|dt| dt.to_rfc3339())
                })
                .flatten();
            out.push(FileEntry {
                path: rel,
                size: meta.len(),
                human: human_bytes(meta.len()),
                modified,
            });
        }
        if truncated {
            break;
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// PS1: memory cards y discos detectados. El emulador los gestiona; aquí solo se exponen.
fn is_media(path: &str) -> bool {
    const MEDIA_EXT: &[&str] = &[
        "mcd", "mc", "srm", "sav", "cue", "bin", "chd", "iso", "pbp", "img",
    ];
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| MEDIA_EXT.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Rota las copias antes de un guardado nuevo: current -> prev-1, prev-1 -> prev-2.
pub fn rotate(paths: &Paths, game_id: u32) -> Result<RotationResult> {
    ensure_saves_dir(paths, game_id)?;
    let p2 = slot_dir(paths, game_id, Slot::Prev2);
    let p1 = slot_dir(paths, game_id, Slot::Prev1);
    let cur = slot_dir(paths, game_id, Slot::Current);

    let mut removed = 0usize;
    let mut moved = 0usize;

    if p2.exists() {
        std::fs::remove_dir_all(&p2).map_err(|e| {
            EmuError::internal(format!("no se pudo eliminar {}: {e}", p2.display()))
        })?;
        removed += 1;
    }
    if p1.exists() {
        std::fs::rename(&p1, &p2).map_err(|e| {
            EmuError::internal(format!("no se pudo rotar {} -> prev-2: {e}", p1.display()))
        })?;
        moved += 1;
    }
    if cur.exists() {
        std::fs::rename(&cur, &p1).map_err(|e| {
            EmuError::internal(format!("no se pudo rotar {} -> prev-1: {e}", cur.display()))
        })?;
        moved += 1;
    }

    Ok(RotationResult {
        game_id,
        moved,
        removed,
        slots: Slot::all()
            .iter()
            .map(|s| slot_info(paths, game_id, *s))
            .collect(),
    })
}

/// Copia un slot a otro de forma atómica (intercambio temporal).
pub fn copy_slot(paths: &Paths, game_id: u32, from: Slot, to: Slot) -> Result<CopyResult> {
    if from == to {
        return Err(EmuError::conflict(
            "el origen y el destino son el mismo slot",
        ));
    }
    ensure_saves_dir(paths, game_id)?;
    let src = slot_dir(paths, game_id, from);
    if !src.is_dir() {
        return Err(EmuError::validation(format!(
            "el slot '{}' no existe para el juego {}",
            from.as_str(),
            game_id
        )));
    }
    let dest = slot_dir(paths, game_id, to);
    let tmp = saves_root(paths).join(format!(
        ".tmp-copy-{}-{}-{}",
        game_id,
        from.as_str(),
        crate::util::now_millis()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let (bytes, files) = copy_dir(&src, &tmp)
        .map_err(|e| EmuError::internal(format!("no se pudo copiar '{}': {e}", src.display())))?;

    let swap = saves_root(paths).join(format!(
        ".tmp-swap-{}-{}-{}",
        game_id,
        to.as_str(),
        crate::util::now_millis()
    ));
    let _ = std::fs::remove_dir_all(&swap);
    if dest.exists() {
        std::fs::rename(&dest, &swap).map_err(|e| {
            let _ = std::fs::remove_dir_all(&tmp);
            EmuError::internal(format!("no se pudo mover el destino: {e}"))
        })?;
    }
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::rename(&swap, &dest);
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(EmuError::internal(format!(
            "no se pudo instalar el slot '{}': {e}",
            dest.display()
        )));
    }
    let _ = std::fs::remove_dir_all(&swap);

    Ok(CopyResult {
        game_id,
        from: from.as_str().to_string(),
        to: to.as_str().to_string(),
        bytes,
        files,
    })
}

/// Restaura un slot sobre `current`, conservando el actual en prev-1/prev-2.
pub fn restore_slot(paths: &Paths, game_id: u32, from: Slot) -> Result<RestoreResult> {
    ensure_saves_dir(paths, game_id)?;
    let src = slot_dir(paths, game_id, from);
    if !src.is_dir() {
        return Err(EmuError::validation(format!(
            "el slot '{}' no existe para el juego {}",
            from.as_str(),
            game_id
        )));
    }
    let current = slot_dir(paths, game_id, Slot::Current);
    let previous_current_existed = current.exists();

    // Copia el origen primero: el cambio de slots puede mover el origen.
    let tmp = saves_root(paths).join(format!(
        ".tmp-restore-{}-{}",
        game_id,
        crate::util::now_millis()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let (bytes, files) = copy_dir(&src, &tmp)
        .map_err(|e| EmuError::internal(format!("no se pudo preparar la restauración: {e}")))?;

    rotate(paths, game_id)?;

    let dest = slot_dir(paths, game_id, Slot::Current);
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(EmuError::internal(format!(
            "no se pudo restaurar sobre '{}': {e}",
            dest.display()
        )));
    }

    Ok(RestoreResult {
        game_id,
        from: from.as_str().to_string(),
        restored_to: Slot::Current.as_str().to_string(),
        previous_current_existed,
        bytes,
        files,
    })
}

/// Instantánea local de los tres slots (nunca sobrescribe guardados).
pub fn snapshot(paths: &Paths, game_id: u32) -> Result<Snapshot> {
    ensure_saves_dir(paths, game_id)?;
    require_game(paths, game_id)?;
    let base = paths.data_dir.join("backups").join(game_id.to_string());
    std::fs::create_dir_all(&base)
        .map_err(|e| EmuError::internal(format!("no se pudo crear {}: {e}", base.display())))?;
    let name = format!("{}-{:04x}", now_epoch(), std::process::id() as u16);
    let dir = base.join(name);
    std::fs::create_dir_all(&dir)
        .map_err(|e| EmuError::internal(format!("no se pudo crear {}: {e}", dir.display())))?;

    let mut slot_snaps = Vec::new();
    let mut total_bytes = 0u64;
    let mut total_files = 0u64;
    let mut included = Vec::new();

    for slot in Slot::all() {
        let src = slot_dir(paths, game_id, slot);
        if !src.is_dir() {
            continue;
        }
        let dst = dir.join(slot.as_str());
        let (bytes, files) = copy_dir(&src, &dst).map_err(|e| {
            EmuError::internal(format!(
                "no se pudo instante el slot {}: {e}",
                slot.as_str()
            ))
        })?;
        total_bytes += bytes;
        total_files += files;
        included.push(slot.as_str().to_string());

        let mut files_sha = Vec::new();
        collect_file_hashes(&dst, &dst, &mut files_sha)?;
        slot_snaps.push(SlotSnapshot {
            slot: slot.as_str().to_string(),
            bytes,
            files,
            files_sha256: files_sha,
        });
    }

    if included.is_empty() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(EmuError::validation(format!(
            "el juego {} no tiene guardados en ningún slot",
            game_id
        )));
    }

    let manifest = Manifest {
        game_id,
        created_at: now_rfc3339(),
        slots: slot_snaps,
    };
    let bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| EmuError::internal(format!("no se pudo serializar el manifiesto: {e}")))?;
    crate::config::write_public(&dir.join("manifest.json"), &bytes)?;

    Ok(Snapshot {
        game_id,
        dir,
        bytes: total_bytes,
        files: total_files,
        slots: included,
    })
}

fn collect_file_hashes(root: &Path, dir: &Path, out: &mut Vec<FileSha>) -> Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return Ok(()),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            collect_file_hashes(root, &path, out)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(root)
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| path.display().to_string());
            let sha = crate::util::sha256_file(&path).map_err(|e| {
                EmuError::internal(format!("no se pudo hashear {}: {e}", path.display()))
            })?;
            out.push(FileSha {
                path: rel,
                size: meta.len(),
                sha256: sha,
            });
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(())
}

fn snapshots(paths: &Paths, game_id: u32) -> Vec<PathBuf> {
    let base = paths.data_dir.join("backups").join(game_id.to_string());
    let mut out: Vec<PathBuf> = std::fs::read_dir(&base)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

fn prune_snapshots(paths: &Paths, game_id: u32, keep: usize) -> Result<usize> {
    if keep == 0 {
        return Ok(0);
    }
    let all = snapshots(paths, game_id);
    if all.len() <= keep {
        return Ok(0);
    }
    let remove = all.len() - keep;
    let mut removed = 0usize;
    for old in all.iter().take(remove) {
        match std::fs::remove_dir_all(old) {
            Ok(()) => removed += 1,
            Err(e) => {
                return Err(EmuError::internal(format!(
                    "no se pudo eliminar la instantánea {}: {e}",
                    old.display()
                )))
            }
        }
    }
    Ok(removed)
}

// ---------------------------------------------------------------------------
// Respaldo al PC de administración
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Smb,
    Scp,
    Rsync,
    Ssh,
}

#[derive(Debug, Clone)]
pub struct BackupTarget {
    pub scheme: Scheme,
    pub host: String,
    pub user: String,
    pub port: u16,
    /// Share para SMB (el primer componente de la ruta); vacío en otros esquemas.
    pub share: String,
    pub path: String,
}

pub fn parse_backup_uri(uri: &str) -> Result<BackupTarget> {
    let uri = uri.trim();
    if uri.is_empty() {
        return Err(EmuError::dependency("backup_uri no está configurada"));
    }
    let (scheme, rest) = if let Some(r) = uri.strip_prefix("smb://") {
        (Scheme::Smb, r)
    } else if let Some(r) = uri.strip_prefix("scp://") {
        (Scheme::Scp, r)
    } else if let Some(r) = uri.strip_prefix("rsync://") {
        (Scheme::Rsync, r)
    } else if let Some(r) = uri.strip_prefix("ssh://") {
        (Scheme::Ssh, r)
    } else if let Some(pos) = uri.find("://") {
        return Err(EmuError::validation(format!(
            "esquema de respaldo no soportado: {}",
            &uri[..pos]
        )));
    } else {
        // host:path / user@host:path
        let (hostpart, path) = split_host_path(uri)
            .ok_or_else(|| EmuError::validation(format!("URI de respaldo no reconocida: {uri}")))?;
        let user = hostpart
            .split('@')
            .next()
            .unwrap_or(hostpart.as_str())
            .to_string();
        let host = hostpart
            .rsplit('@')
            .next()
            .unwrap_or(hostpart.as_str())
            .to_string();
        return Ok(BackupTarget {
            scheme: Scheme::Rsync,
            host,
            user,
            port: 22,
            share: String::new(),
            path: path.trim_start_matches('/').to_string(),
        });
    };

    let (authority, path) = split_host_path(rest)
        .ok_or_else(|| EmuError::validation(format!("URI de respaldo sin host: {uri}")))?;
    let mut user = String::new();
    let mut host = authority;
    if let Some(at) = host.rfind('@') {
        user = host[..at].to_string();
        host = host[at + 1..].to_string();
    }
    if host.is_empty() {
        return Err(EmuError::validation(format!(
            "URI de respaldo sin host: {uri}"
        )));
    }
    let (host, port) = match host.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => {
            (h.to_string(), p.parse().unwrap_or(22))
        }
        _ => (host, 22),
    };
    // SMB: el primer componente de la ruta es el share de la unidad.
    let (share, path) = if scheme == Scheme::Smb {
        match path.split_once('/') {
            Some((share, rest)) => (share.to_string(), rest.to_string()),
            None => (path.clone(), String::new()),
        }
    } else {
        (String::new(), path)
    };
    Ok(BackupTarget {
        scheme,
        host,
        user,
        port,
        share,
        path,
    })
}

fn split_host_path(value: &str) -> Option<(String, String)> {
    let value = value.trim();
    let slash = value.find('/');
    let colon = value.find(':');
    match (slash, colon) {
        (Some(s), Some(c)) if c < s => {
            // host:path (posible puerto host:port)
            let (host, path) = value.split_at(c);
            Some((host.to_string(), path[1..].to_string()))
        }
        (Some(s), _) => {
            let (host, path) = value.split_at(s);
            Some((host.to_string(), path[1..].to_string()))
        }
        _ => None,
    }
}

pub fn is_laptop_target(target: &BackupTarget, cfg: &crate::config::Config) -> bool {
    let laptop = cfg.laptop.address();
    if laptop.is_empty() {
        return false;
    }
    let host = target.host.to_ascii_lowercase();
    let laptop = laptop.to_ascii_lowercase();
    if host == laptop {
        return true;
    }
    // Un nombre de host que coincida con el del portátil, aunque tenga dominio.
    host.split('.').next() == laptop.split('.').next() && host.len() <= laptop.len() + 4
}

/// Planifica y ejecuta el envío. `program` en config permite un ejecutable propio
/// con el contrato `push <local_dir> <uri>` (usado por los tests y por integradores).
pub fn deliver_backup(
    paths: &Paths,
    local: &Path,
    target: &BackupTarget,
) -> Result<(String, String)> {
    let cfg = &paths.config;
    let remote = format!(
        "{}://{}/{}",
        match target.scheme {
            Scheme::Smb => "smb",
            Scheme::Scp => "scp",
            Scheme::Rsync => "rsync",
            Scheme::Ssh => "ssh",
        },
        target.host,
        target.path
    );

    if !cfg.backup.program.trim().is_empty() {
        let output = run_command(&CommandSpec {
            program: cfg.backup.program.clone(),
            args: vec![
                "push".to_string(),
                local.display().to_string(),
                remote.clone(),
            ],
            timeout: std::time::Duration::from_secs(300),
            ..Default::default()
        })
        .map_err(|e| EmuError::dependency(format!("backup program falló: {e}")))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(EmuError::dependency(format!(
                "backup program salió con {:?}: {}",
                output.status.code(),
                sanitize(&stderr)
            )));
        }
        return Ok(("program".to_string(), remote));
    }

    match target.scheme {
        Scheme::Smb => deliver_smb(paths, local, target),
        Scheme::Scp => deliver_scp(paths, local, target),
        Scheme::Rsync => deliver_rsync(paths, local, target),
        Scheme::Ssh => deliver_ssh(paths, local, target),
    }
}

impl Default for CommandSpec {
    fn default() -> Self {
        Self {
            program: String::new(),
            args: Vec::new(),
            cwd: None,
            stdin: None,
            timeout: std::time::Duration::from_secs(120),
        }
    }
}

fn deliver_smb(paths: &Paths, local: &Path, target: &BackupTarget) -> Result<(String, String)> {
    if cfg!(not(unix)) {
        // smbclient es una herramienta POSIX; en Windows no se ejecuta.
        return Err(EmuError::dependency(
            "smbclient no está disponible en esta plataforma",
        ));
    }
    if target.user.is_empty() && paths.config.backup.username.is_empty() {
        return Err(EmuError::dependency(
            "backup_uri smb sin usuario: configura backup.username",
        ));
    }
    let user = if target.user.is_empty() {
        paths.config.backup.username.clone()
    } else {
        target.user.clone()
    };
    let password = paths.config.backup.password.clone();
    let auth = paths.data_dir.join(".smb-auth.tmp");
    write_private(
        &auth,
        format!("username={user}\npassword={password}\n").as_bytes(),
    )
    .map_err(|e| EmuError::internal(format!("no se pudo preparar credenciales SMB: {e}")))?;

    let share_path = format!(
        "//{}/{}",
        target.host,
        if target.share.is_empty() {
            "share"
        } else {
            &target.share
        }
    );
    let remote_dir = if target.path.is_empty() {
        "/"
    } else {
        target.path.as_str()
    };
    let cmd = format!(
        "recurse ON; prompt OFF; cd {}; mput *",
        shell_quote(remote_dir)
    );
    let args = vec![
        share_path,
        "-A".to_string(),
        auth.display().to_string(),
        "-c".to_string(),
        cmd,
    ];
    let result = run_command(&CommandSpec {
        program: "smbclient".to_string(),
        args,
        cwd: Some(local.to_path_buf()),
        timeout: std::time::Duration::from_secs(300),
        ..Default::default()
    });
    let _ = std::fs::remove_file(&auth);
    match result {
        Ok(output) if output.status.success() => {
            Ok(("smbclient".to_string(), target_display(target)))
        }
        Ok(output) => Err(EmuError::dependency(format!(
            "smbclient falló con {:?}: {}",
            output.status.code(),
            sanitize(&String::from_utf8_lossy(&output.stderr))
        ))),
        Err(e) => Err(EmuError::dependency(format!(
            "smbclient no disponible: {e}"
        ))),
    }
}

fn deliver_scp(paths: &Paths, local: &Path, target: &BackupTarget) -> Result<(String, String)> {
    let user = if target.user.is_empty() {
        paths.config.panel.ssh_user.clone()
    } else {
        target.user.clone()
    };
    let mut args = vec!["scp".to_string(), "-P".to_string(), target.port.to_string()];
    if !paths.config.panel.ssh_key.trim().is_empty() {
        args.push("-i".to_string());
        args.push(paths.config.panel.ssh_key.clone());
    }
    args.push("-o".to_string());
    args.push("BatchMode=yes".to_string());
    args.push("-r".to_string());
    args.push(local.display().to_string());
    args.push(format!(
        "{user}@{}:{}",
        target.host,
        ensure_slash(&target.path)
    ));
    run_ssh_command(args, "scp")
}

fn deliver_rsync(paths: &Paths, local: &Path, target: &BackupTarget) -> Result<(String, String)> {
    let user = if target.user.is_empty() {
        paths.config.panel.ssh_user.clone()
    } else {
        target.user.clone()
    };
    let args = vec![
        "rsync".to_string(),
        "-a".to_string(),
        "--delete".to_string(),
        format!("{}/", local.display()),
        format!("{user}@{}:{}", target.host, ensure_slash(&target.path)),
    ];
    run_ssh_command(args, "rsync")
}

fn deliver_ssh(paths: &Paths, local: &Path, target: &BackupTarget) -> Result<(String, String)> {
    let user = if target.user.is_empty() {
        paths.config.panel.ssh_user.clone()
    } else {
        target.user.clone()
    };
    let parent = local
        .parent()
        .ok_or_else(|| EmuError::internal("instantánea sin directorio padre"))?;
    let basename = local
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| EmuError::internal("instantánea sin nombre"))?;
    let remote_dir = if target.path.is_empty() {
        "/".to_string()
    } else {
        target.path.clone()
    };
    let remote_cmd = format!(
        "mkdir -p {} && tar -C {} -cf - {} | tar -xf - -C {}",
        shell_quote(&remote_dir),
        shell_quote(&parent.display().to_string()),
        shell_quote(basename),
        shell_quote(&remote_dir)
    );
    let mut args = vec![
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        "-o".to_string(),
        "ConnectTimeout=10".to_string(),
    ];
    if !paths.config.panel.ssh_key.trim().is_empty() {
        args.push("-i".to_string());
        args.push(paths.config.panel.ssh_key.clone());
    }
    args.push("-p".to_string());
    args.push(target.port.to_string());
    args.push(format!("{user}@{}", target.host));
    args.push(remote_cmd);
    run_ssh_command(args, "ssh")
}

fn ensure_slash(path: &str) -> String {
    if path.is_empty() {
        return "/".to_string();
    }
    if path.ends_with('/') {
        path.to_string()
    } else {
        format!("{path}/")
    }
}

fn run_ssh_command(args: Vec<String>, kind: &str) -> Result<(String, String)> {
    let output = run_command(&CommandSpec {
        program: kind.to_string(),
        args,
        timeout: std::time::Duration::from_secs(300),
        ..Default::default()
    });
    match output {
        Ok(output) if output.status.success() => Ok((kind.to_string(), String::new())),
        Ok(output) => Err(EmuError::dependency(format!(
            "{kind} falló con {:?}: {}",
            output.status.code(),
            sanitize(&String::from_utf8_lossy(&output.stderr))
        ))),
        Err(e) => Err(EmuError::dependency(format!("{kind} no disponible: {e}"))),
    }
}

fn target_display(target: &BackupTarget) -> String {
    format!(
        "{}://{}:{}",
        scheme_str(target.scheme),
        target.host,
        target.path
    )
}

fn scheme_str(scheme: Scheme) -> &'static str {
    match scheme {
        Scheme::Smb => "smb",
        Scheme::Scp => "scp",
        Scheme::Rsync => "rsync",
        Scheme::Ssh => "ssh",
    }
}

/// Respaldo completo: instantánea local + envío al PC. Si el envío falla, sale 4
/// y conserva la instantánea; no toca los guardados actuales.
pub fn backup_to_pc(paths: &Paths, game_id: u32) -> Result<BackupResult> {
    let snap = snapshot(paths, game_id)?;
    let uri = paths.config.panel.backup_uri.trim();
    if uri.is_empty() {
        return Err(EmuError::dependency(
            "backup_not_configured: configura panel.backup_uri (PC de administración, nunca el portátil)",
        ));
    }
    let target = parse_backup_uri(uri)?;
    if is_laptop_target(&target, &paths.config) {
        return Err(EmuError::conflict(
            "el respaldo no puede apuntar al portátil: el PC de administración es destino",
        ));
    }

    let (mode, _remote) = deliver_backup(paths, &snap.dir, &target).map_err(|e| {
        // La instantánea local se conserva para diagnóstico; los guardados actuales no cambian.
        e
    })?;

    let kept = prune_snapshots(paths, game_id, paths.config.backup.keep as usize)?;
    Ok(BackupResult {
        game_id,
        snapshot_dir: snap.dir.display().to_string(),
        snapshot_bytes: snap.bytes,
        snapshot_files: snap.files,
        remote_target: target_display(&target),
        remote_mode: mode,
        remote_ok: true,
        kept_snapshots: kept + 1,
        message: format!(
            "respaldo del juego {} enviado a {} ({} bytes, {} archivos)",
            game_id,
            target_display(&target),
            human_bytes(snap.bytes),
            snap.files
        ),
    })
}

fn sanitize(text: &str) -> String {
    crate::sanitize::sanitize_text(text).text
}

/// Tests unitarios de rotación y validación de slots.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Paths};
    use crate::util::SHA256_HEX_LEN;
    use std::path::PathBuf;

    fn test_paths() -> (tempfile_dir, Paths) {
        let base =
            std::env::temp_dir().join(format!("emustream-test-{}", crate::util::unique_test_tag()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("etc/emustream")).unwrap();
        std::fs::write(
            base.join("etc/emustream/config.toml"),
            "[pi]\ndata_dir = \"/var/lib/emustream\"\n",
        )
        .unwrap();
        let tmp = tempfile_dir(base.clone());
        let paths = Paths::load(Some(base), None).unwrap();
        (tmp, paths)
    }

    struct tempfile_dir(PathBuf);
    impl Drop for tempfile_dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write_save(paths: &Paths, game: u32, slot: Slot, name: &str, content: &str) {
        let dir = slot_dir(paths, game, slot);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), content).unwrap();
    }

    #[test]
    fn rotation_keeps_three_copies() {
        let (_tmp, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        write_save(&paths, 1, Slot::Current, "sav", "one");
        rotate(&paths, 1).unwrap();
        assert!(!slot_dir(&paths, 1, Slot::Current).exists());
        assert_eq!(
            std::fs::read_to_string(slot_dir(&paths, 1, Slot::Prev1).join("sav")).unwrap(),
            "one"
        );

        write_save(&paths, 1, Slot::Current, "sav", "two");
        rotate(&paths, 1).unwrap();
        assert_eq!(
            std::fs::read_to_string(slot_dir(&paths, 1, Slot::Prev1).join("sav")).unwrap(),
            "two"
        );
        assert_eq!(
            std::fs::read_to_string(slot_dir(&paths, 1, Slot::Prev2).join("sav")).unwrap(),
            "one"
        );

        write_save(&paths, 1, Slot::Current, "sav", "three");
        rotate(&paths, 1).unwrap();
        assert_eq!(
            std::fs::read_to_string(slot_dir(&paths, 1, Slot::Prev1).join("sav")).unwrap(),
            "three"
        );
        assert_eq!(
            std::fs::read_to_string(slot_dir(&paths, 1, Slot::Prev2).join("sav")).unwrap(),
            "two"
        );
    }

    #[test]
    fn copy_and_restore_slots() {
        let (_tmp, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        write_save(&paths, 2, Slot::Current, "a", "A");
        write_save(&paths, 2, Slot::Prev1, "old", "OLD");

        let copied = copy_slot(&paths, 2, Slot::Current, Slot::Prev1).unwrap();
        assert_eq!(copied.files, 1);
        assert_eq!(
            std::fs::read_to_string(slot_dir(&paths, 2, Slot::Prev1).join("a")).unwrap(),
            "A"
        );

        let restored = restore_slot(&paths, 2, Slot::Prev1).unwrap();
        assert!(restored.previous_current_existed);
        assert_eq!(
            std::fs::read_to_string(slot_dir(&paths, 2, Slot::Current).join("a")).unwrap(),
            "A"
        );
        // Tras restaurar, el viejo current está en prev-1.
        assert!(slot_dir(&paths, 2, Slot::Prev1).join("a").exists());
    }

    #[test]
    fn copy_to_same_slot_is_conflict() {
        let (_tmp, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        let err = copy_slot(&paths, 3, Slot::Current, Slot::Current).unwrap_err();
        assert_eq!(err.exit_code(), 5);
    }

    #[test]
    fn missing_slot_is_validation() {
        let (_tmp, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        let err = copy_slot(&paths, 4, Slot::Prev1, Slot::Current).unwrap_err();
        assert_eq!(err.exit_code(), 6);
    }

    #[test]
    fn slot_parser() {
        assert_eq!(Slot::parse("current"), Some(Slot::Current));
        assert_eq!(Slot::parse("prev-1"), Some(Slot::Prev1));
        assert_eq!(Slot::parse("prev-2"), Some(Slot::Prev2));
        assert_eq!(Slot::parse("nope"), None);
        assert_eq!(Slot::Current.as_str(), "current");
    }

    #[test]
    fn backup_uri_parsing() {
        let t = parse_backup_uri("smb://admin-pc/share/emustream-saves").unwrap();
        assert_eq!(t.scheme, Scheme::Smb);
        assert_eq!(t.host, "admin-pc");
        assert_eq!(t.share, "share");
        assert_eq!(t.path, "emustream-saves");

        let t = parse_backup_uri("scp://user@192.168.1.50/backups/emustream").unwrap();
        assert_eq!(t.scheme, Scheme::Scp);
        assert_eq!(t.user, "user");
        assert_eq!(t.host, "192.168.1.50");

        let t = parse_backup_uri("rsync://admin-pc/backups").unwrap();
        assert_eq!(t.scheme, Scheme::Rsync);

        let t = parse_backup_uri("admin-pc:/backups/emustream").unwrap();
        assert_eq!(t.scheme, Scheme::Rsync);
        assert_eq!(t.host, "admin-pc");
    }

    #[test]
    fn laptop_target_is_rejected() {
        let mut cfg = Config::default();
        cfg.laptop.host = "portatil.local".to_string();
        let target = BackupTarget {
            scheme: Scheme::Rsync,
            host: "portatil.local".to_string(),
            user: "emustream".to_string(),
            port: 22,
            share: String::new(),
            path: "saves".to_string(),
        };
        assert!(is_laptop_target(&target, &cfg));
    }

    #[test]
    fn sha256_length_constant() {
        assert_eq!(SHA256_HEX_LEN, 64);
    }
}
