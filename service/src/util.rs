//! Utilidades comunes: tiempo, escritura atómica, hashes y rutas.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub fn now_rfc3339() -> String {
    chrono::Local::now().to_rfc3339()
}

pub fn now_epoch() -> i64 {
    chrono::Local::now().timestamp()
}

pub fn now_millis() -> u128 {
    chrono::Utc::now().timestamp_millis() as u128
}

/// Etiqueta única para directorios temporales de tests (los tests corren en paralelo).
static TEST_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn unique_test_tag() -> String {
    use std::sync::atomic::Ordering;
    format!(
        "{}-{}",
        std::process::id(),
        TEST_SEQ.fetch_add(1, Ordering::Relaxed)
    )
}

/// Escribe un archivo de forma atómica (temporal + renombrado).
pub fn atomic_write(path: &Path, bytes: &[u8], mode: Option<u32>) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "ruta sin nombre"))?;
    let tmp = path.with_file_name(format!(".{}.tmp.{}", file_name, std::process::id()));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    let _ = mode;
    #[cfg(unix)]
    {
        if let Some(mode) = mode {
            std::fs::set_permissions(&tmp, std::os::unix::fs::PermissionsExt::from_mode(mode))?;
        }
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn read_opt(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let bytes = fs::read(path)?;
    Ok(sha256_hex(&bytes))
}

/// Longitud de un SHA-256 en hex (64 caracteres).
pub const SHA256_HEX_LEN: usize = 64;

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

pub fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hi = (bytes[i] as char).to_digit(16)?;
        let lo = (bytes[i + 1] as char).to_digit(16)?;
        out.push((hi << 4 | lo) as u8);
        i += 2;
    }
    Some(out)
}

pub fn human_bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if n < 1024 {
        return format!("{} B", n);
    }
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{:.1} {}", value, UNITS[unit])
}

/// Remapea rutas del sistema bajo `--root` (solo rutas POSIX absolutas).
/// Las rutas relativas se resuelven contra el directorio actual.
pub fn remap_path(path: &Path, root: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(stripped) = s.strip_prefix('/') {
        return root.join(stripped);
    }
    if Path::new(s.as_ref()).is_absolute() {
        // En Windows una ruta absoluta del host se conserva: el --root es de pruebas
        // y las rutas temporales ya están bajo el directorio temporal.
        return path.to_path_buf();
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(path)
}

pub fn ensure_dir(path: &Path) -> std::io::Result<()> {
    fs::create_dir_all(path)
}

pub fn list_json_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// Copia un directorio entero (recursivo) a `dst`, creando los directorios.
/// Devuelve (bytes, archivos). Falla si `src` no existe o no es directorio.
pub fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<(u64, u64)> {
    let meta = fs::metadata(src)?;
    if !meta.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{} no es un directorio", src.display()),
        ));
    }
    copy_dir_into(src, dst)?;
    Ok(dir_stats(dst))
}

fn copy_dir_into(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_into(&entry.path(), &target)?;
        } else if ty.is_file() {
            fs::copy(entry.path(), &target)?;
        }
        // Symlinks y especiales: se ignoran para no escapar de la partición.
    }
    Ok(())
}

/// Tamaño y número de archivos de una raíz (0 si no existe).
pub fn dir_stats(path: &Path) -> (u64, u64) {
    let mut bytes = 0u64;
    let mut files = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            let meta = entry.metadata();
            match meta {
                Ok(m) if m.is_dir() => {
                    let (b, f) = dir_stats(&p);
                    bytes += b;
                    files += f;
                }
                Ok(m) if m.is_file() => {
                    bytes += m.len();
                    files += 1;
                }
                _ => {}
            }
        }
    }
    (bytes, files)
}

pub fn exists_dir(path: &Path) -> bool {
    path.is_dir()
}

/// Escapa un argumento para un shell POSIX (`sh -c` / remoto).
pub fn shell_quote(value: &str) -> String {
    if value.is_empty() {
        return "''".to_string();
    }
    let needs_quote = value
        .chars()
        .any(|c| !(c.is_ascii_alphanumeric() || "-_./:@%+=,".contains(c)));
    if !needs_quote {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Ejecuta un programa con cwd, entrada estándar y límite de tiempo.
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<std::path::PathBuf>,
    pub stdin: Option<Vec<u8>>,
    pub timeout: std::time::Duration,
}

impl CommandSpec {
    pub fn new(program: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            program: program.into(),
            args,
            cwd: None,
            stdin: None,
            timeout: std::time::Duration::from_secs(120),
        }
    }
}

/// Ejecuta y devuelve la salida. En error, mensaje con causa (incluye timeout).
pub fn run_command(spec: &CommandSpec) -> std::result::Result<std::process::Output, String> {
    use std::io::Write;

    let mut cmd = std::process::Command::new(&spec.program);
    cmd.args(&spec.args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    if let Some(cwd) = &spec.cwd {
        cmd.current_dir(cwd);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("no se pudo ejecutar {}: {e}", spec.program))?;

    let stdin_handle = spec.stdin.clone().map(|data| {
        let stdin = child.stdin.take().expect("stdin piped");
        std::thread::spawn(move || {
            let mut stdin = stdin;
            let _ = stdin.write_all(&data);
        })
    });

    let deadline = std::time::Instant::now() + spec.timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_status)) => {
                if let Some(h) = stdin_handle {
                    let _ = h.join();
                }
                return child.wait_with_output().map_err(|e| e.to_string());
            }
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "timeout de {}s al ejecutar {}",
                        spec.timeout.as_secs(),
                        spec.program
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => return Err(format!("error esperando a {}: {e}", spec.program)),
        }
    }
}

/// Ejecuta sin entrada ni cwd (atalayó para comandos simples).
pub fn run_with_timeout<I, S>(
    program: &str,
    args: I,
    timeout: std::time::Duration,
) -> Result<std::process::Output, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    run_command(&CommandSpec {
        program: program.to_string(),
        args: args
            .into_iter()
            .map(|s| s.as_ref().to_os_string().to_string_lossy().to_string())
            .collect(),
        cwd: None,
        stdin: None,
        timeout,
    })
}
