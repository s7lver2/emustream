//! Actualizaciones con staging, comprobación y rollback.
//!
//! `apply`: lee el manifiesto, descarga el artefacto a staging, verifica SHA-256
//! (y tamaño), guarda la versión actual en `previous`, activa la nueva, ejecuta la
//! comprobación (`<release>/emustreamctl --self-test`) y solo entonces la deja
//! como current. Si falla, restaura `previous` y sale 4. Nunca toca guardados,
//! biblioteca ni configuración.
//!
//! El artefacto debe ser un fichero ejecutable que contenga `emustreamctl` (o que
//! sea el propio binario). No se descargan juegos/BIOS.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::{copy_file, Paths};
use crate::error::{EmuError, Result};
use crate::util::{now_rfc3339, run_command, sha256_file, CommandSpec, SHA256_HEX_LEN};

pub const UPDATE_TEST_TIMEOUT_SECS: u64 = 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    pub sha256: String,
    pub artifact: String,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl Manifest {
    pub fn validate(&self) -> Result<()> {
        if self.version.trim().is_empty() {
            return Err(EmuError::validation("el manifiesto no tiene version"));
        }
        if self.artifact.trim().is_empty() {
            return Err(EmuError::validation("el manifiesto no tiene artifact"));
        }
        let sha = self.sha256.trim();
        if sha.len() != SHA256_HEX_LEN || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(EmuError::validation(
                "el manifiesto no tiene un sha256 hexadecimal de 64 caracteres",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReleaseRecord {
    pub version: String,
    pub sha256: String,
    pub size: u64,
    pub release_dir: String,
    pub installed_at: String,
}

impl ReleaseRecord {
    pub fn from_manifest(version: &str, sha256: &str, size: u64, release_dir: &Path) -> Self {
        Self {
            version: version.to_string(),
            sha256: sha256.to_string(),
            size,
            release_dir: release_dir.display().to_string(),
            installed_at: now_rfc3339(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckResult {
    pub current_version: Option<String>,
    pub latest_version: Option<String>,
    pub updates_pending: bool,
    pub channel: Option<String>,
    pub manifest: Option<String>,
    pub checked_at: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApplyResult {
    pub from_version: Option<String>,
    pub version: String,
    pub previous_version: Option<String>,
    pub release_dir: String,
    pub sha256: String,
    pub size: u64,
    pub tested: bool,
    pub staged: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RollbackResult {
    pub from_version: Option<String>,
    pub version: String,
    pub previous_version: Option<String>,
    pub release_dir: String,
    pub tested: bool,
    pub message: String,
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match std::fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(None),
        Ok(text) => serde_json::from_str(&text).map(Some).map_err(|e| {
            EmuError::internal(format!(
                "estado de actualización inválido en {}: {e}",
                path.display()
            ))
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(EmuError::internal(format!(
            "no se pudo leer {}: {e}",
            path.display()
        ))),
    }
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| EmuError::internal(format!("no se pudo serializar el estado: {e}")))?;
    crate::config::write_public(path, &bytes)
}

pub fn current_record(paths: &Paths) -> Result<Option<ReleaseRecord>> {
    read_json(&paths.current_release_file())
}

pub fn previous_record(paths: &Paths) -> Result<Option<ReleaseRecord>> {
    read_json(&paths.previous_release_file())
}

fn current_version(paths: &Paths) -> Result<Option<String>> {
    Ok(current_record(paths)?.map(|r| r.version))
}

/// Localiza el manifiesto: ruta local, file:// o http(s) vía curl.
pub fn read_manifest(paths: &Paths) -> Result<Manifest> {
    let src = paths.config.update.manifest.trim().to_string();
    if src.is_empty() {
        return Err(EmuError::dependency(
            "update_manifest_missing: configura update.manifest (ruta, file:// o http(s))",
        ));
    }

    let text = if src.starts_with("http://") || src.starts_with("https://") {
        let output = run_command(&CommandSpec {
            program: "curl".to_string(),
            args: vec![
                "-fsSL".to_string(),
                "--max-time".to_string(),
                "20".to_string(),
                src.clone(),
            ],
            timeout: std::time::Duration::from_secs(25),
            ..Default::default()
        });
        match output {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                return Err(EmuError::dependency(format!(
                    "manifest_unavailable: curl salió con {:?}: {}",
                    o.status.code(),
                    crate::sanitize::sanitize_text(&err).text
                )));
            }
            Err(e) => {
                return Err(EmuError::dependency(format!(
                    "manifest_unavailable: no se pudo ejecutar curl: {e}"
                )))
            }
        }
    } else {
        let path = if let Some(stripped) = src.strip_prefix("file://") {
            PathBuf::from(stripped)
        } else {
            PathBuf::from(src)
        };
        let path = remap_under_root(&path, paths);
        match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                return Err(EmuError::dependency(format!(
                    "manifest_unavailable: no se pudo leer {}: {e}",
                    path.display()
                )))
            }
        }
    };

    let manifest: Manifest = serde_json::from_str(&text)
        .map_err(|e| EmuError::validation(format!("manifiesto de actualización inválido: {e}")))?;
    manifest.validate()?;
    Ok(manifest)
}

fn remap_under_root(path: &Path, paths: &Paths) -> PathBuf {
    if let Some(root) = &paths.root {
        let s = path.to_string_lossy();
        if s.starts_with('/') {
            return root.join(s.trim_start_matches('/'));
        }
        if Path::new(s.as_ref()).is_absolute() {
            return path.to_path_buf();
        }
    }
    path.to_path_buf()
}

pub fn check(paths: &Paths) -> Result<CheckResult> {
    let current = current_version(paths)?;
    let cfg = &paths.config;
    if cfg.update.manifest.trim().is_empty() {
        return Ok(CheckResult {
            current_version: current,
            latest_version: None,
            updates_pending: false,
            channel: Some(cfg.update.channel.clone()),
            manifest: None,
            checked_at: now_rfc3339(),
            note: Some("sin update.manifest configurado".to_string()),
        });
    }
    match read_manifest(paths) {
        Ok(manifest) => {
            let pending = current.as_deref().map_or(true, |c| c != manifest.version);
            Ok(CheckResult {
                current_version: current.clone(),
                latest_version: Some(manifest.version.clone()),
                updates_pending: pending,
                channel: manifest
                    .channel
                    .clone()
                    .or_else(|| Some(cfg.update.channel.clone())),
                manifest: Some(manifest.artifact.clone()),
                checked_at: now_rfc3339(),
                note: None,
            })
        }
        Err(e) => Err(e),
    }
}

fn staging_dir(paths: &Paths, version: &str) -> PathBuf {
    paths
        .staging_dir()
        .join(format!("{version}-{}", std::process::id()))
}

/// Descarga/copia el artefacto respetando el `--root`.
fn fetch_artifact_for(paths: &Paths, source: &str, dest: &Path) -> Result<u64> {
    let source = source.trim();
    if source.starts_with("http://") || source.starts_with("https://") {
        let output = run_command(&CommandSpec {
            program: "curl".to_string(),
            args: vec![
                "-fsSL".to_string(),
                "--max-time".to_string(),
                "300".to_string(),
                "-o".to_string(),
                dest.display().to_string(),
                source.to_string(),
            ],
            timeout: std::time::Duration::from_secs(320),
            ..Default::default()
        });
        return match output {
            Ok(o) if o.status.success() => std::fs::metadata(dest)
                .map(|m| m.len())
                .map_err(|e| EmuError::internal(format!("no se pudo leer el artefacto: {e}"))),
            Ok(o) => Err(EmuError::dependency(format!(
                "artifact_download_failed: curl salió con {:?}",
                o.status.code()
            ))),
            Err(e) => Err(EmuError::dependency(format!(
                "artifact_download_failed: no se pudo ejecutar curl: {e}"
            ))),
        };
    }
    let raw = PathBuf::from(source);
    let path = remap_under_root(&raw, paths);
    copy_file(&path, dest).map_err(|e| {
        EmuError::dependency(format!(
            "artifact_unavailable: no se pudo copiar {}: {e}",
            path.display()
        ))
    })
}

fn remove_dir_all_if_exists(path: &Path) {
    match std::fs::remove_dir_all(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => eprintln!("advertencia: no se pudo limpiar {}: {e}", path.display()),
    }
}

fn write_release(release_dir: &Path, record: &ReleaseRecord) -> Result<()> {
    std::fs::create_dir_all(release_dir).map_err(|e| {
        EmuError::internal(format!("no se pudo crear {}: {e}", release_dir.display()))
    })?;
    let manifest = serde_json::json!({
        "version": record.version,
        "sha256": record.sha256,
        "size": record.size,
        "installed_at": record.installed_at,
    });
    let bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| EmuError::internal(format!("no se pudo serializar el release: {e}")))?;
    crate::config::write_public(&release_dir.join("release.json"), &bytes)
}

fn run_release_test(release_dir: &Path, paths: &Paths) -> std::io::Result<String> {
    let bin = release_dir.join("emustreamctl");
    if !bin.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("{} no contiene emustreamctl", release_dir.display()),
        ));
    }
    let output = run_command(&CommandSpec {
        program: bin.display().to_string(),
        args: if paths.root.is_some() {
            vec![
                "--root".to_string(),
                paths.root.clone().unwrap().display().to_string(),
                "--self-test".to_string(),
            ]
        } else {
            vec!["--self-test".to_string()]
        },
        timeout: std::time::Duration::from_secs(UPDATE_TEST_TIMEOUT_SECS),
        ..Default::default()
    })
    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!(
                "el binario nuevo falló la comprobación ({:?}): {}",
                output.status.code(),
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ))
    }
}

fn default_runner(release_dir: &Path, paths: &Paths) -> std::io::Result<String> {
    run_release_test(release_dir, paths)
}

pub fn apply(paths: &Paths) -> Result<ApplyResult> {
    apply_with(paths, default_runner)
}

pub fn apply_with<F>(paths: &Paths, run_test: F) -> Result<ApplyResult>
where
    F: FnOnce(&Path, &Paths) -> std::io::Result<String>,
{
    paths.ensure_dirs()?;
    let manifest = read_manifest(paths)?;
    let current = current_record(paths)?;
    if current
        .as_ref()
        .map(|c| c.version == manifest.version)
        .unwrap_or(false)
    {
        return Ok(ApplyResult {
            from_version: current.as_ref().map(|c| c.version.clone()),
            version: manifest.version.clone(),
            previous_version: previous_record(paths)?.map(|p| p.version),
            release_dir: current
                .as_ref()
                .map(|c| c.release_dir.clone())
                .unwrap_or_default(),
            sha256: manifest.sha256.clone(),
            size: manifest.size.unwrap_or(0),
            tested: true,
            staged: false,
            message: "la versión ya está instalada".to_string(),
        });
    }

    let staging = staging_dir(paths, &manifest.version);
    remove_dir_all_if_exists(&staging);
    std::fs::create_dir_all(&staging)
        .map_err(|e| EmuError::internal(format!("no se pudo crear {}: {e}", staging.display())))?;

    let artifact = staging.join("artifact");
    let size = fetch_artifact_for(paths, &manifest.artifact, &artifact)?;
    let actual_sha = sha256_file(&artifact)
        .map_err(|e| EmuError::internal(format!("no se pudo hashear el artefacto: {e}")))?;
    if actual_sha != manifest.sha256 || manifest.size.map(|s| s != size).unwrap_or(false) {
        remove_dir_all_if_exists(&staging);
        return Err(EmuError::validation(format!(
            "checksum_mismatch: se esperaba {} y se obtuvo {} ({} bytes)",
            manifest.sha256, actual_sha, size
        )));
    }

    let previous = current.clone().or(previous_record(paths)?);
    let release_dir = paths.releases_dir().join(&manifest.version);
    if release_dir.exists() {
        remove_dir_all_if_exists(&staging);
        return Err(EmuError::conflict(format!(
            "ya existe una release para la versión {}",
            manifest.version
        )));
    }

    // Guarda la versión actual antes de activar nada.
    if let Some(current) = &current {
        write_json(&paths.previous_release_file(), current)?;
    }

    std::fs::create_dir_all(&release_dir).map_err(|e| {
        EmuError::internal(format!("no se pudo crear {}: {e}", release_dir.display()))
    })?;
    let installed = release_dir.join("emustreamctl");
    if let Err(e) = std::fs::rename(&artifact, &installed) {
        remove_dir_all_if_exists(&release_dir);
        if let Some(current) = &current {
            let _ = write_json(&paths.previous_release_file(), current);
        }
        return Err(EmuError::internal(format!(
            "no se pudo instalar el artefacto: {e}"
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&installed, std::fs::Permissions::from_mode(0o755));
    }

    let record =
        ReleaseRecord::from_manifest(&manifest.version, &manifest.sha256, size, &release_dir);
    write_release(&release_dir, &record)?;

    // Activa solo después de dejar instalado el artefacto.
    write_json(&paths.current_release_file(), &record)?;

    // Comprobación: si falla, rollback automático.
    match run_test(&release_dir, paths) {
        Ok(_output) => {
            let _ = std::fs::remove_dir_all(&staging);
            prune_releases(paths, paths.config.update.keep_releases as usize)?;
            Ok(ApplyResult {
                from_version: current.as_ref().map(|c| c.version.clone()),
                version: manifest.version.clone(),
                previous_version: previous.as_ref().map(|p| p.version.clone()),
                release_dir: release_dir.display().to_string(),
                sha256: manifest.sha256.clone(),
                size,
                tested: true,
                staged: true,
                message: format!(
                    "actualización {} aplicada y comprobada{}",
                    manifest.version,
                    previous
                        .as_ref()
                        .map(|p| format!(" desde {}", p.version))
                        .unwrap_or_default()
                ),
            })
        }
        Err(e) => {
            // Rollback automático: se restaura previous y la release fallida queda
            // bajo failed-<version> para diagnóstico, sin como current.
            restore_after_failed_apply(paths, previous.as_ref(), &manifest.version, &release_dir)?;
            remove_dir_all_if_exists(&staging);
            Err(EmuError::dependency(format!(
                "update_failed: la comprobación falló y se revirtió: {e}"
            )))
        }
    }
}

fn restore_after_failed_apply(
    paths: &Paths,
    previous: Option<&ReleaseRecord>,
    failed_version: &str,
    failed_dir: &Path,
) -> Result<()> {
    match previous {
        Some(prev) => {
            write_json(&paths.current_release_file(), prev)?;
            let failed = paths
                .releases_dir()
                .join(format!("failed-{failed_version}"));
            if failed_dir.exists() {
                let _ = std::fs::rename(failed_dir, &failed);
            }
            // No se deja `previous` apuntando a la release que falló.
            let _ = std::fs::remove_file(&paths.previous_release_file());
        }
        None => {
            let _ = std::fs::remove_file(&paths.current_release_file());
            let _ = std::fs::remove_dir_all(failed_dir);
        }
    }
    Ok(())
}

pub fn rollback_with<F>(paths: &Paths, run_test: F) -> Result<RollbackResult>
where
    F: FnOnce(&Path, &Paths) -> std::io::Result<String>,
{
    paths.ensure_dirs()?;
    let previous = previous_record(paths)?
        .ok_or_else(|| EmuError::conflict("no hay una versión anterior para revertir"))?;
    let current = current_record(paths)?;

    // Prueba la release a la que se va a restaurar antes de intercambiar.
    let release_dir = PathBuf::from(&previous.release_dir);
    let output = run_test(&release_dir, paths)
        .map_err(|e| EmuError::dependency(format!("rollback_test_failed: {e}")))?;

    let from_version = current.as_ref().map(|c| c.version.clone());
    let previous_label = from_version
        .clone()
        .unwrap_or_else(|| "ninguna".to_string());
    write_json(
        &paths.previous_release_file(),
        current.as_ref().unwrap_or(&previous),
    )?;
    write_json(&paths.current_release_file(), &previous)?;
    prune_releases(paths, paths.config.update.keep_releases as usize)?;
    let _ = output;

    Ok(RollbackResult {
        from_version: from_version.clone(),
        version: previous.version.clone(),
        previous_version: from_version,
        release_dir: previous.release_dir.clone(),
        tested: true,
        message: format!(
            "revertido a {} (antes {})",
            previous.version, previous_label
        ),
    })
}

pub fn rollback(paths: &Paths) -> Result<RollbackResult> {
    rollback_with(paths, run_release_test)
}

fn releases_list(paths: &Paths) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(&paths.releases_dir())
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| {
        let ma = std::fs::metadata(a).and_then(|m| m.modified()).ok();
        let mb = std::fs::metadata(b).and_then(|m| m.modified()).ok();
        mb.cmp(&ma)
    });
    out
}

fn prune_releases(paths: &Paths, keep: usize) -> Result<()> {
    if keep == 0 {
        return Ok(());
    }
    let current = current_record(paths)?;
    let previous = previous_record(paths)?;
    let keep_current = current
        .as_ref()
        .map(|c| c.release_dir.clone())
        .unwrap_or_default();
    let keep_previous = previous
        .as_ref()
        .map(|p| p.release_dir.clone())
        .unwrap_or_default();

    let all = releases_list(paths);
    let mut kept = 0usize;
    for dir in &all {
        let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if name.starts_with("failed-") {
            continue;
        }
        let is_current = dir.display().to_string() == keep_current;
        let is_previous = dir.display().to_string() == keep_previous;
        if is_current || is_previous {
            kept += 1;
            continue;
        }
        if kept < keep {
            kept += 1;
        } else if let Err(e) = std::fs::remove_dir_all(dir) {
            return Err(EmuError::internal(format!(
                "no se pudo limpiar la release {}: {e}",
                dir.display()
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempDir(PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn test_paths() -> (TempDir, Paths) {
        let base =
            std::env::temp_dir().join(format!("emustream-upd-{}", crate::util::unique_test_tag()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("etc/emustream")).unwrap();
        let cfg = base.join("etc/emustream/config.toml");
        std::fs::write(
            &cfg,
            format!(
                "[pi]\ndata_dir = \"/var/lib/emustream\"\n[update]\nmanifest = \"{}\"\nkeep_releases = 3\n",
                base.join("manifest.json").display().to_string().replace('\\', "/")
            ),
        )
        .unwrap();
        let paths = Paths::load(Some(base.clone()), Some(cfg.clone())).unwrap();
        (TempDir(base), paths)
    }

    fn now_epoch_for_test() -> i64 {
        crate::util::now_epoch()
    }

    fn write_manifest(paths: &Paths, version: &str, artifact: &Path, sha: &str, size: u64) {
        let manifest_path: PathBuf = paths.config.update.manifest.parse().unwrap();
        let manifest = serde_json::json!({
            "version": version,
            "sha256": sha,
            "size": size,
            "artifact": artifact.display().to_string(),
            "channel": "stable",
        });
        crate::config::write_public(&manifest_path, &serde_json::to_vec(&manifest).unwrap())
            .unwrap();
    }

    #[test]
    fn manifest_validation() {
        let ok = Manifest {
            version: "1.2.3".into(),
            sha256: "a".repeat(64),
            artifact: "/tmp/x".into(),
            size: Some(10),
            channel: None,
            notes: None,
        };
        assert!(ok.validate().is_ok());

        let bad = Manifest {
            version: "1.2.3".into(),
            sha256: "short".into(),
            artifact: "/tmp/x".into(),
            size: None,
            channel: None,
            notes: None,
        };
        assert_eq!(bad.validate().unwrap_err().exit_code(), 6);
    }

    #[test]
    fn apply_with_success_activates_and_tests() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        let artifact = paths.data_dir.join("artifact.bin");
        std::fs::write(&artifact, b"new binary").unwrap();
        let sha = sha256_file(&artifact).unwrap();
        write_manifest(&paths, "1.2.3", &artifact, &sha, 10);

        let result = apply_with(&paths, |release, _paths| {
            assert!(release.join("emustreamctl").is_file());
            Ok("ok".to_string())
        })
        .unwrap();

        assert_eq!(result.version, "1.2.3");
        assert!(result.tested);
        assert!(result.release_dir.contains("1.2.3"));
        assert!(PathBuf::from(&result.release_dir)
            .join("emustreamctl")
            .is_file());
        assert!(current_record(&paths).unwrap().is_some());
        assert!(previous_record(&paths).unwrap().is_none());
    }

    #[test]
    fn apply_with_test_failure_rolls_back() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        // Una release previa funcional.
        let prev_artifact = paths.data_dir.join("prev.bin");
        std::fs::write(&prev_artifact, b"prev").unwrap();
        let prev_sha = sha256_file(&prev_artifact).unwrap();
        write_manifest(&paths, "1.1.0", &prev_artifact, &prev_sha, 4);
        apply_with(&paths, |_, _| Ok("ok".to_string())).unwrap();

        // Nueva release que falla la comprobación.
        let new_artifact = paths.data_dir.join("new.bin");
        std::fs::write(&new_artifact, b"new").unwrap();
        let new_sha = sha256_file(&new_artifact).unwrap();
        write_manifest(&paths, "1.2.0", &new_artifact, &new_sha, 3);

        let err = apply_with(&paths, |_, _| -> std::io::Result<String> {
            Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                "fallo simulado",
            ))
        })
        .unwrap_err();
        assert_eq!(err.exit_code(), 4);
        assert!(err.message.contains("update_failed"));
        assert_eq!(current_record(&paths).unwrap().unwrap().version, "1.1.0");
        // La release fallida no es current y previous no apunta a ella.
        assert!(previous_record(&paths).unwrap().is_none());
        let current = current_record(&paths).unwrap().unwrap();
        assert!(!PathBuf::from(&current.release_dir)
            .to_string_lossy()
            .contains("failed-"));
        assert!(PathBuf::from(&current.release_dir)
            .join("emustreamctl")
            .is_file());
        // Queda una copia para diagnóstico.
        assert!(paths.releases_dir().join("failed-1.2.0").is_dir());
    }

    #[test]
    fn checksum_mismatch_does_not_activate() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        let artifact = paths.data_dir.join("a.bin");
        std::fs::write(&artifact, b"contenido").unwrap();
        let sha = sha256_file(&artifact).unwrap();
        write_manifest(&paths, "2.0.0", &artifact, &"0".repeat(64), 9);

        let err = apply_with(&paths, |_, _| Ok("ok".to_string())).unwrap_err();
        assert_eq!(err.exit_code(), 6);
        assert!(err.message.contains("checksum_mismatch"));
        assert!(current_record(&paths).unwrap().is_none());
    }

    #[test]
    fn rollback_swaps_current_and_previous() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        let a = paths.data_dir.join("a.bin");
        let b = paths.data_dir.join("b.bin");
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(&b, b"b").unwrap();
        write_manifest(&paths, "1.0.0", &a, &sha256_file(&a).unwrap(), 1);
        apply_with(&paths, |_, _| Ok("ok".to_string())).unwrap();
        write_manifest(&paths, "1.1.0", &b, &sha256_file(&b).unwrap(), 1);
        apply_with(&paths, |_, _| Ok("ok".to_string())).unwrap();
        assert_eq!(current_record(&paths).unwrap().unwrap().version, "1.1.0");

        let result = rollback_with(&paths, |_, _| Ok("ok".to_string())).unwrap();
        assert_eq!(result.version, "1.0.0");
        assert_eq!(current_record(&paths).unwrap().unwrap().version, "1.0.0");
        assert_eq!(result.from_version.as_deref(), Some("1.1.0"));
    }

    #[test]
    fn rollback_without_previous_is_conflict() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        let err = rollback(&paths).unwrap_err();
        assert_eq!(err.exit_code(), 5);
    }

    #[test]
    fn apply_without_manifest_is_dependency() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        // Cambiar el manifiesto a una ruta inexistente.
        let cfg = paths.config_path.clone();
        let text = std::fs::read_to_string(&cfg).unwrap().replace(
            &paths.config.update.manifest,
            &base_missing(&paths).replace('\\', "/"),
        );
        std::fs::write(&cfg, text).unwrap();
        let paths = Paths::load(Some(paths.root.clone().expect("root")), Some(cfg)).unwrap();
        let err = apply(&paths).unwrap_err();
        assert_eq!(err.exit_code(), 4);
        assert!(err.message.contains("manifest_unavailable"));
    }

    fn base_missing(paths: &Paths) -> String {
        paths
            .root
            .as_ref()
            .unwrap()
            .join("does-not-exist.json")
            .display()
            .to_string()
    }

    #[test]
    fn protected_paths_are_not_used_for_releases() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        let before_library = crate::util::sha256_file(&paths.library_file()).ok();
        let before_config = std::fs::read(&paths.config_path).unwrap();
        let before_saves = crate::util::dir_stats(&paths.saves_root());

        let artifact = paths.data_dir.join("art.bin");
        std::fs::write(&artifact, b"x").unwrap();
        let sha = sha256_file(&artifact).unwrap();
        write_manifest(&paths, "9.9.9", &artifact, &sha, 1);
        let _ = apply_with(&paths, |_, _| Ok("ok".to_string()));

        assert_eq!(
            before_library,
            crate::util::sha256_file(&paths.library_file()).ok()
        );
        assert_eq!(before_config, std::fs::read(&paths.config_path).unwrap());
        assert_eq!(before_saves, crate::util::dir_stats(&paths.saves_root()));
        // Las releases viven solo en updates/.
        assert!(paths.releases_dir().exists());
        assert!(!paths.library_dir().join("9.9.9").exists());
    }
}
