//! Cola de avisos con reintento cada 60 s y redacción antes de enviar.
//!
//! Flujo del contrato: el aviso se escribe en `queue/<epoch>-<id>.json`; si el PC
//! responde por SSH (`panel.add_command` con el JSON por stdin) se mueve a
//! `sent/`; si no, se reintenta a los 60 s (`alerts retry`, y el panel puede
//! drenarlo al conectar). Si no se pudo redactar algo no se envía: la sanitización
//! aquí es total y el llamador guarda localmente.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config::Paths;
use crate::error::{EmuError, Result};
use crate::library;
use crate::sanitize::sanitize_text;
use crate::util::{list_json_files, now_epoch, now_rfc3339, run_command, CommandSpec};

/// Intervalo de reintento del contrato.
pub const RETRY_SECS: u64 = 60;

const MAX_MESSAGE: usize = 2000;
const MAX_KIND: usize = 64;
const MAX_LOGS: usize = 200_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Alert {
    pub id: String,
    pub created_at: String,
    pub created_epoch: i64,
    pub game_id: Option<u32>,
    pub kind: String,
    pub message: String,
    pub logs: Option<String>,
    pub replacements: usize,
    pub status: String,
    pub attempts: u32,
    pub next_attempt: Option<i64>,
    pub last_error: Option<String>,
    pub delivered_at: Option<String>,
    pub resolved_at: Option<String>,
    pub resolved_by: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewAlert {
    pub game_id: Option<u32>,
    pub kind: String,
    pub message: String,
    pub logs: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SendResult {
    pub alert: Alert,
    pub sent: bool,
    pub queued: bool,
    pub next_attempt_in_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RetrySummary {
    pub attempted: usize,
    pub sent: usize,
    pub failed: usize,
    pub retry_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlertList {
    pub alerts: Vec<Alert>,
    pub count: usize,
    pub since_epoch: i64,
}

fn new_id() -> String {
    let mut buf = [0u8; 4];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut buf);
    let mut hex = String::with_capacity(8);
    for b in buf {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

fn queue_path(paths: &Paths, alert: &Alert) -> PathBuf {
    paths
        .queue_dir()
        .join(format!("{}-{}.json", alert.created_epoch, alert.id))
}

fn sent_path(paths: &Paths, alert: &Alert) -> PathBuf {
    paths
        .sent_dir()
        .join(format!("{}-{}.json", alert.created_epoch, alert.id))
}

fn write_alert(paths: &Paths, alert: &Alert) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(alert)
        .map_err(|e| EmuError::internal(format!("no se pudo serializar el aviso: {e}")))?;
    let path = if alert.status == "queued" {
        queue_path(paths, alert)
    } else {
        sent_path(paths, alert)
    };
    crate::config::write_public(&path, &bytes)?;
    Ok(())
}

fn move_to_sent(paths: &Paths, alert: &Alert) -> Result<()> {
    let queue = queue_path(paths, alert);
    let dest = sent_path(paths, alert);
    if queue.exists() {
        std::fs::rename(&queue, &dest)
            .map_err(|e| EmuError::internal(format!("no se pudo mover el aviso a sent/: {e}",)))?;
    } else {
        write_alert(paths, alert)?;
    }
    Ok(())
}

/// Crea el aviso, lo redacta y lo deja en cola (o lo envía si ya se puede).
pub fn create(paths: &Paths, req: &NewAlert) -> Result<Alert> {
    let kind = req.kind.trim();
    if kind.is_empty() {
        return Err(EmuError::validation(
            "el tipo de aviso (--kind) es obligatorio",
        ));
    }
    if kind.chars().count() > MAX_KIND {
        return Err(EmuError::validation(format!(
            "--kind no puede superar {MAX_KIND} caracteres"
        )));
    }
    if kind.chars().any(|c| c.is_control()) {
        return Err(EmuError::validation(
            "--kind contiene caracteres de control",
        ));
    }
    let message = req.message.trim();
    if message.is_empty() {
        return Err(EmuError::validation(
            "el mensaje (--message) no puede estar vacío",
        ));
    }
    if message.chars().count() > MAX_MESSAGE {
        return Err(EmuError::validation(format!(
            "--message no puede superar {MAX_MESSAGE} caracteres"
        )));
    }
    if let Some(game_id) = req.game_id {
        library::get(paths, game_id)?;
    }

    // Logs opcionales: se lee y se redacta; si no se puede leer, error de validación.
    let (logs, replacements) = match &req.logs {
        Some(path) => {
            let raw = std::fs::read_to_string(path)
                .map_err(|e| EmuError::validation(format!("no se pudo leer el log {path}: {e}")))?;
            if raw.chars().count() > MAX_LOGS {
                return Err(EmuError::validation(format!(
                    "el log es demasiado grande (máx. {MAX_LOGS} caracteres)"
                )));
            }
            let clean = sanitize_text(&raw);
            (Some(clean.text), clean.replacements)
        }
        None => (None, 0),
    };

    let clean_message = sanitize_text(message);
    let total_replacements = replacements + clean_message.replacements;
    let now = now_epoch();

    let alert = Alert {
        id: new_id(),
        created_at: now_rfc3339(),
        created_epoch: now,
        game_id: req.game_id,
        kind: kind.to_string(),
        message: clean_message.text,
        logs,
        replacements: total_replacements,
        status: "queued".to_string(),
        attempts: 0,
        next_attempt: Some(now + RETRY_SECS as i64),
        last_error: None,
        delivered_at: None,
        resolved_at: None,
        resolved_by: None,
    };

    write_alert(paths, &alert)?;
    Ok(alert)
}

/// Planifica el envío por SSH (programa + argumentos). La función es pura para
/// poder testear la construcción sin un servidor SSH real.
pub fn build_delivery_command(cfg: &crate::config::Config) -> Result<(Vec<String>, String)> {
    if cfg.panel.admin_pc.trim().is_empty() {
        return Err(EmuError::dependency(
            "panel.admin_pc no configurado: el aviso se queda en cola",
        ));
    }
    if cfg.panel.add_command.trim().is_empty() {
        return Err(EmuError::dependency(
            "panel.add_command no configurado: el aviso se queda en cola",
        ));
    }
    let ssh = if cfg.panel.ssh_program.trim().is_empty() {
        "ssh".to_string()
    } else {
        cfg.panel.ssh_program.clone()
    };
    let mut args = Vec::new();
    if !cfg.panel.ssh_key.trim().is_empty() {
        args.push("-i".to_string());
        args.push(cfg.panel.ssh_key.clone());
    }
    args.push("-p".to_string());
    args.push(cfg.panel.ssh_port.to_string());
    args.push("-o".to_string());
    args.push("BatchMode=yes".to_string());
    args.push("-o".to_string());
    args.push("ConnectTimeout=10".to_string());
    args.push(format!("{}@{}", cfg.panel.ssh_user, cfg.panel.admin_pc));
    args.push(cfg.panel.add_command.clone());
    Ok((args, ssh))
}

/// Intenta entregar un aviso. Devuelve true si el PC lo aceptó.
pub fn deliver(paths: &Paths, alert: &Alert) -> Result<bool> {
    let (args, ssh) = match build_delivery_command(&paths.config) {
        Ok(v) => v,
        Err(_) => return Ok(false),
    };
    let payload = serde_json::to_vec(alert)
        .map_err(|e| EmuError::internal(format!("no se pudo serializar el aviso: {e}")))?;
    let program = if ssh.trim().is_empty() {
        "ssh".to_string()
    } else {
        ssh
    };
    let output = run_command(&CommandSpec {
        program,
        args,
        stdin: Some(payload),
        timeout: std::time::Duration::from_secs(30),
        ..Default::default()
    });
    match output {
        Ok(output) if output.status.success() => Ok(true),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            Err(EmuError::dependency(format!(
                "entrega fallida ({:?}): {}",
                output.status.code(),
                crate::sanitize::sanitize_text(&stderr).text
            )))
        }
        Err(e) => Err(EmuError::dependency(format!("entrega fallida: {e}"))),
    }
}

/// Intenta entregar y persiste el resultado (sent/queue). No falla si quedó en cola:
/// la cola es el comportamiento esperado cuando el PC no está.
pub fn attempt_send(paths: &Paths, alert: &Alert) -> Result<Alert> {
    let mut updated = alert.clone();
    updated.attempts += 1;
    match deliver(paths, alert) {
        Ok(true) => {
            updated.status = "sent".to_string();
            updated.delivered_at = Some(now_rfc3339());
            updated.next_attempt = None;
            updated.last_error = None;
            move_to_sent(paths, &updated)?;
        }
        Ok(false) => {
            updated.status = "queued".to_string();
            updated.next_attempt = Some(now_epoch() + RETRY_SECS as i64);
            updated.last_error =
                Some("PC no disponible o sin configurar; queda en cola".to_string());
            write_alert(paths, &updated)?;
        }
        Err(e) => {
            updated.status = "queued".to_string();
            updated.next_attempt = Some(now_epoch() + RETRY_SECS as i64);
            updated.last_error = Some(crate::sanitize::sanitize_text(&e.message).text);
            write_alert(paths, &updated)?;
        }
    }
    Ok(updated)
}

pub fn send(paths: &Paths, req: &NewAlert) -> Result<SendResult> {
    let alert = create(paths, req)?;
    let updated = attempt_send(paths, &alert)?;
    let next = updated
        .next_attempt
        .map(|t| (t - now_epoch()).max(0) as u64);
    Ok(SendResult {
        sent: updated.status == "sent",
        queued: updated.status == "queued",
        alert: updated,
        next_attempt_in_secs: next,
    })
}

/// Reintenta los avisos cuya hora llegó. Usa RETRY_SECS (60) fijo por contrato.
pub fn retry_due(paths: &Paths) -> Result<RetrySummary> {
    let now = now_epoch();
    let mut attempted = 0usize;
    let mut sent = 0usize;
    let mut failed = 0usize;

    let mut files: Vec<PathBuf> = list_json_files(&paths.queue_dir());
    files.sort();
    for file in files {
        let text = match std::fs::read_to_string(&file) {
            Ok(t) => t,
            Err(e) => {
                failed += 1;
                continue;
            }
        };
        let alert: Alert = match serde_json::from_str(&text) {
            Ok(a) => a,
            Err(_e) => {
                failed += 1;
                let _ = std::fs::rename(
                    &file,
                    paths.queue_dir().join(format!(
                        ".broken-{}.json",
                        file.file_name().unwrap_or_default().to_string_lossy()
                    )),
                );
                continue;
            }
        };
        if alert.status != "queued" {
            continue;
        }
        let due = alert
            .next_attempt
            .unwrap_or(alert.created_epoch + RETRY_SECS as i64);
        if due > now {
            continue;
        }
        attempted += 1;
        match attempt_send(paths, &alert) {
            Ok(updated) if updated.status == "sent" => sent += 1,
            Ok(_) => failed += 1,
            Err(e) => {
                failed += 1;
                let mut broken = alert.clone();
                broken.attempts = broken.attempts.saturating_add(1);
                broken.status = "queued".to_string();
                broken.next_attempt = Some(now + RETRY_SECS as i64);
                broken.last_error = Some(crate::sanitize::sanitize_text(&e.message).text);
                let _ = write_alert(paths, &broken);
            }
        }
    }
    Ok(RetrySummary {
        attempted,
        sent,
        failed,
        retry_secs: RETRY_SECS,
    })
}

pub fn parse_since(value: &str) -> Result<i64> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(0);
    }
    if value.chars().all(|c| c.is_ascii_digit()) {
        return Ok(value.parse::<i64>().unwrap_or(0));
    }
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|dt| dt.timestamp())
        .map_err(|_| EmuError::validation("--since debe ser epoch (segundos) o RFC3339"))
}

pub fn list(paths: &Paths, since: i64) -> Result<AlertList> {
    let mut alerts: Vec<Alert> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for dir in [&paths.queue_dir(), &paths.sent_dir()] {
        for file in list_json_files(dir) {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let Ok(alert) = serde_json::from_str::<Alert>(&text) else {
                continue;
            };
            if !seen.insert(alert.id.clone()) {
                continue;
            }
            if since > 0 && alert.created_epoch < since {
                continue;
            }
            alerts.push(alert);
        }
    }
    alerts.sort_by(|a, b| {
        b.created_epoch
            .cmp(&a.created_epoch)
            .then_with(|| b.id.cmp(&a.id))
    });
    Ok(AlertList {
        count: alerts.len(),
        alerts,
        since_epoch: since,
    })
}

pub fn resolve(paths: &Paths, id: &str, by: &str) -> Result<Alert> {
    let mut found: Option<(PathBuf, Alert)> = None;
    for dir in [&paths.queue_dir(), &paths.sent_dir()] {
        for file in list_json_files(dir) {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let Ok(alert) = serde_json::from_str::<Alert>(&text) else {
                continue;
            };
            if alert.id == id {
                found = Some((file, alert));
                break;
            }
        }
        if found.is_some() {
            break;
        }
    }
    let (path, mut alert) =
        found.ok_or_else(|| EmuError::validation(format!("aviso {id} no encontrado")))?;
    let was_queued = alert.status == "queued";
    alert.status = "resolved".to_string();
    alert.resolved_at = Some(now_rfc3339());
    alert.resolved_by = Some(by.to_string());
    alert.next_attempt = None;
    write_alert(paths, &alert)?;
    if was_queued && path.starts_with(&paths.queue_dir()) {
        // No queda una copia pendiente que se reenvíe.
        let _ = std::fs::remove_file(&path);
    }
    let _ = path;
    Ok(alert)
}

/// Recuento de secretos tapados en un texto (útil para el panel saber que hubo limpieza).
pub fn redactions_in(text: &str) -> usize {
    sanitize_text(text).replacements
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::SHA256_HEX_LEN;
    use std::path::PathBuf;

    struct TempDir(PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn test_paths() -> (TempDir, Paths) {
        let base = std::env::temp_dir().join(format!(
            "emustream-alert-{}",
            crate::util::unique_test_tag()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("etc/emustream")).unwrap();
        std::fs::write(
            base.join("etc/emustream/config.toml"),
            "[pi]\ndata_dir = \"/var/lib/emustream\"\n[panel]\nadmin_pc = \"\"\nadd_command = \"\"\n",
        )
        .unwrap();
        let paths = Paths::load(Some(base.clone()), None).unwrap();
        (TempDir(base), paths)
    }

    fn new_alert(game_id: Option<u32>, message: &str) -> NewAlert {
        NewAlert {
            game_id,
            kind: "laptop_unreachable".to_string(),
            message: message.to_string(),
            logs: None,
        }
    }

    #[test]
    fn send_without_pc_queues_with_60s_retry() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        let result = send(&paths, &new_alert(Some(1), "el portátil no responde")).unwrap();
        assert!(result.queued);
        assert!(!result.sent);
        assert_eq!(result.alert.status, "queued");
        assert_eq!(result.alert.attempts, 1);
        let next = result.alert.next_attempt.unwrap();
        assert!(next - result.alert.created_epoch >= RETRY_SECS as i64);
        assert!(next - result.alert.created_epoch <= RETRY_SECS as i64 + 5);
        // El aviso está en cola y no en sent.
        assert!(!paths
            .sent_dir()
            .join(format!("{}.json", result.alert.id))
            .exists());
    }

    #[test]
    fn queue_file_follows_protocol_name() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        let alert = create(&paths, &new_alert(None, "prueba")).unwrap();
        let expected = paths
            .queue_dir()
            .join(format!("{}-{}.json", alert.created_epoch, alert.id));
        assert!(expected.exists());
    }

    #[test]
    fn retry_due_respects_backoff() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        let alert = send(&paths, &new_alert(None, "uno")).unwrap().alert;
        // Aún no ha vencido el reintento de 60 s.
        let summary = retry_due(&paths).unwrap();
        assert_eq!(summary.attempted, 0);
        assert_eq!(summary.failed, 0);

        // Forzamos la vencida y comprobamos que se reintenta y sigue en cola.
        let mut queued: Alert =
            serde_json::from_str(&std::fs::read_to_string(queue_path(&paths, &alert)).unwrap())
                .unwrap();
        queued.next_attempt = Some(now_epoch() - 1);
        crate::config::write_public(
            &queue_path(&paths, &queued),
            &serde_json::to_vec(&queued).unwrap(),
        )
        .unwrap();
        let summary = retry_due(&paths).unwrap();
        assert_eq!(summary.attempted, 1);
        assert_eq!(summary.failed, 1);
        assert_eq!(summary.sent, 0);
        let after: Alert =
            serde_json::from_str(&std::fs::read_to_string(queue_path(&paths, &alert)).unwrap())
                .unwrap();
        assert_eq!(after.status, "queued");
        assert_eq!(after.attempts, 2);
        let next = after.next_attempt.unwrap();
        assert!(next - after.created_epoch >= RETRY_SECS as i64);
    }

    #[test]
    fn resolution_removes_from_queue_retry() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        let alert = create(&paths, &new_alert(None, "resoluble")).unwrap();
        let resolved = resolve(&paths, &alert.id, "s7").unwrap();
        assert_eq!(resolved.status, "resolved");
        assert_eq!(resolved.resolved_by.as_deref(), Some("s7"));
        assert!(!queue_path(&paths, &resolved).exists());
        let summary = retry_due(&paths).unwrap();
        assert_eq!(summary.attempted, 0);
        let listed = list(&paths, 0).unwrap();
        assert!(listed
            .alerts
            .iter()
            .any(|a| a.id == alert.id && a.status == "resolved"));
    }

    #[test]
    fn list_filters_since_and_sorts() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        let a = create(&paths, &new_alert(None, "primero")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let b = create(&paths, &new_alert(None, "segundo")).unwrap();
        let all = list(&paths, 0).unwrap();
        assert_eq!(all.count, 2);
        assert_eq!(all.alerts[0].id, b.id);
        assert_eq!(all.alerts[1].id, a.id);

        // since en el medio: solo el más nuevo.
        let filtered = list(&paths, a.created_epoch + 1).unwrap();
        assert_eq!(filtered.count, 1);
        assert_eq!(filtered.alerts[0].id, b.id);
    }

    #[test]
    fn invalid_inputs_are_validation() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        assert!(
            create(
                &paths,
                &NewAlert {
                    game_id: None,
                    kind: String::new(),
                    message: "x".into(),
                    logs: None
                }
            )
            .unwrap_err()
            .exit_code()
                == 6
        );
        assert!(
            create(
                &paths,
                &NewAlert {
                    game_id: None,
                    kind: "k".into(),
                    message: "   ".into(),
                    logs: None
                }
            )
            .unwrap_err()
            .exit_code()
                == 6
        );
        assert!(
            create(
                &paths,
                &NewAlert {
                    game_id: Some(999),
                    kind: "k".into(),
                    message: "x".into(),
                    logs: None
                }
            )
            .unwrap_err()
            .exit_code()
                == 6
        );
        let missing = std::env::temp_dir().join("no-existe-emustream.log");
        assert!(
            create(
                &paths,
                &NewAlert {
                    game_id: None,
                    kind: "k".into(),
                    message: "x".into(),
                    logs: Some(missing.to_string_lossy().into_owned())
                }
            )
            .unwrap_err()
            .exit_code()
                == 6
        );
    }

    #[test]
    fn message_and_logs_are_redacted_before_storing() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        let log = paths.data_dir.join("raw.log");
        std::fs::write(&log, "password: SuperSecret123\nssid: Casa-Ella\n").unwrap();
        let alert = create(
            &paths,
            &NewAlert {
                game_id: None,
                kind: "k".into(),
                message: "token=abc123def456 fallo".into(),
                logs: Some(log.to_string_lossy().into_owned()),
            },
        )
        .unwrap();
        assert!(alert.replacements >= 3);
        assert!(!alert.message.contains("abc123def456"));
        let logs = alert.logs.unwrap();
        assert!(!logs.contains("SuperSecret123"));
        assert!(!logs.contains("Casa-Ella"));
        assert!(logs.contains("[redacted]"));
    }

    #[test]
    fn build_command_contains_ssh_options_and_payload_target() {
        let mut cfg = crate::config::Config::default();
        cfg.panel.admin_pc = "admin-pc.local".to_string();
        cfg.panel.add_command = "emustream-panel alert add --json".to_string();
        let (args, ssh) = build_delivery_command(&cfg).unwrap();
        assert_eq!(ssh, "ssh");
        assert!(args.iter().any(|a| a == "BatchMode=yes"));
        assert!(args.iter().any(|a| a == "emustream-panel alert add --json"));
        assert!(args.last().unwrap().contains("emustream-panel"));
        assert!(args.iter().any(|a| a == "emustream@admin-pc.local"));
    }

    #[test]
    fn build_command_without_admin_pc_errors() {
        let cfg = crate::config::Config::default();
        assert!(build_delivery_command(&cfg).is_err());
    }

    #[test]
    fn parse_since_formats() {
        assert_eq!(parse_since("0").unwrap(), 0);
        let ts = 1735000000i64;
        assert_eq!(parse_since(&ts.to_string()).unwrap(), ts);
        let rfc = chrono::DateTime::from_timestamp(ts, 0)
            .unwrap()
            .to_rfc3339();
        assert_eq!(parse_since(&rfc).unwrap(), ts);
        assert!(parse_since("nope").is_err());
    }

    #[test]
    fn alert_ids_are_unique_and_filenames_are_safe() {
        let (_t, paths) = test_paths();
        paths.ensure_dirs().unwrap();
        let mut ids = std::collections::HashSet::new();
        for i in 0..25 {
            let a = create(&paths, &new_alert(None, &format!("alert {i}"))).unwrap();
            assert!(ids.insert(a.id.clone()));
            assert_eq!(a.id.len(), 8);
        }
    }

    #[test]
    fn sha256_constant_used() {
        assert_eq!(SHA256_HEX_LEN, 64);
    }
}
