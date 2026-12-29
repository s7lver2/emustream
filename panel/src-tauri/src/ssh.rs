//! Ejecución de `ssh emustream@pi emustreamctl ...` y parseo del contrato JSON.
//!
//! Reglas de fallback (docs/PROTOCOL.md y BRIEF.md):
//! * Si SSH no se puede ejecutar/obtener respuesta (sin Pi, sin cliente, timeout) el
//!   panel cae al mock persistente y lo marca DEMO.
//! * Si la Pi responde con un error del protocolo (`ok:false`, código 3/4/5/6/70) se
//!   propaga tal cual: es un fallo real, no falta de hardware.

use crate::model::{error_from_envelope, error_from_exit, AppError};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

pub const DEFAULT_TIMEOUT_S: u64 = 20;

#[derive(Clone, Debug)]
pub struct SshOutput {
    pub stdout: String,
    pub stderr: String,
    pub code: i32,
}

fn kill_tree(pid: u32) {
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("taskkill");
        c.arg("/PID").arg(pid.to_string()).arg("/T").arg("/F");
        c
    } else {
        let mut c = Command::new("kill");
        c.arg(pid.to_string());
        c
    };
    let _ = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// Ejecuta el comando SSH con timeout. `program` permite inyectar un `ssh` de prueba
/// (en las pruebas de integración se usa un .bat falso).
pub fn run_ssh_timeout(
    program: &str,
    host: &str,
    user: &str,
    args: &[&str],
    timeout_s: u64,
) -> Result<SshOutput, AppError> {
    let mut cmd = Command::new(program);
    cmd.arg("-o")
        .arg("BatchMode=yes")
        .arg("-o")
        .arg("ConnectTimeout=4")
        .arg("-o")
        .arg("StrictHostKeyChecking=accept-new")
        .arg("-o")
        .arg("LogLevel=ERROR")
        .arg(format!("{}@{}", user, host))
        .arg("emustreamctl")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let child = cmd.spawn().map_err(|e| {
        AppError::ssh_unreachable(format!(
            "no se pudo ejecutar «{program}» (¿hay OpenSSH/cliente SSH?): {e}"
        ))
    })?;
    let pid = child.id();

    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = child.wait_with_output();
        let _ = tx.send(res);
    });
    let killer = thread::spawn(move || {
        thread::sleep(Duration::from_secs(timeout_s));
        kill_tree(pid);
    });

    match rx.recv_timeout(Duration::from_secs(timeout_s)) {
        Ok(Ok(output)) => {
            let _ = killer.join();
            Ok(SshOutput {
                stdout: String::from_utf8_lossy(&output.stdout).trim().to_string(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
                code: output.status.code().unwrap_or(-1),
            })
        }
        Ok(Err(e)) => Err(AppError::ssh_unreachable(format!("falló al leer la salida SSH: {e}"))),
        Err(_) => {
            kill_tree(pid);
            Err(AppError::ssh_unreachable(format!(
                "timeout de {timeout_s}s al hablar con {user}@{host}"
            )))
        }
    }
}

pub fn run_ssh(
    host: &str,
    user: &str,
    args: &[&str],
) -> Result<SshOutput, AppError> {
    run_ssh_timeout("ssh", host, user, args, DEFAULT_TIMEOUT_S)
}

/// Parsea la stdout de `emustreamctl`: una línea JSON con `ok` y `data`.
pub fn parse_envelope(stdout: &str) -> Result<Value, AppError> {
    let line = stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .last()
        .ok_or_else(|| AppError::ssh_unreachable("emustreamctl no devolvió JSON en stdout"))?;
    let value: Value = serde_json::from_str(line).map_err(|e| {
        AppError::ssh_unreachable(format!("JSON inválido de emustreamctl: {e}"))
    })?;
    if value.get("ok").and_then(|v| v.as_bool()) == Some(false) {
        return Err(error_from_envelope(&value));
    }
    Ok(value)
}

/// Devuelve el objeto `data` (o el propio envelope si no lo trae).
pub fn data_value(envelope: &Value) -> Result<&Value, AppError> {
    envelope
        .get("data")
        .ok_or_else(|| AppError::ssh_unreachable("respuesta sin campo «data»"))
}

/// Busca un array en `data` aceptando las formas habituales del contrato:
/// `data.games`, `data.items`, un array directo, o un objeto con la clave pedida.
pub fn array_field<'a>(data: &'a Value, keys: &[&str]) -> Result<Vec<&'a Value>, AppError> {
    if let Some(arr) = data.as_array() {
        return Ok(arr.iter().collect());
    }
    for key in keys {
        if let Some(arr) = data.get(*key).and_then(|v| v.as_array()) {
            return Ok(arr.iter().collect());
        }
    }
    Err(AppError::ssh_unreachable(format!(
        "la respuesta no contiene un array en ninguna de las claves {keys:?}"
    )))
}

pub fn u64_field(data: &Value, keys: &[&str], default: u64) -> u64 {
    for key in keys {
        if let Some(v) = data.get(*key).and_then(|v| v.as_u64()) {
            return v;
        }
    }
    default
}

/// Interpreta la salida de un comando SSH: éxito o error de protocolo.
pub fn classify(output: SshOutput) -> Result<Value, AppError> {
    if output.code != 0 {
        // Si aun así trae JSON de error, usamos su código/mensaje.
        if let Ok(value) = parse_envelope(&output.stdout) {
            if value.get("ok").and_then(|v| v.as_bool()) != Some(true) {
                return Err(error_from_envelope(&value));
            }
        }
        return Err(error_from_exit(output.code, &output.stderr));
    }
    parse_envelope(&output.stdout)
}

pub fn parse_or_error<T: DeserializeOwned>(value: &Value) -> Result<T, AppError> {
    serde_json::from_value(value.clone())
        .map_err(|e| AppError::ssh_unreachable(format!("respuesta con esquema inesperado: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fake_ssh(dir: &PathBuf, body: &str, exit_code: i32) -> PathBuf {
        let path = dir.join("ssh.bat");
        let mut script = String::from("@echo off\r\n");
        script.push_str(&format!("{body}\r\n"));
        if exit_code != 0 {
            script.push_str(&format!("exit /b {exit_code}\r\n"));
        }
        std::fs::write(&path, script).unwrap();
        path
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "emustream-ssh-test-{name}-{}-{}",
            std::process::id(),
            uuid_simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn uuid_simple() -> u128 {
        // Suficiente para pruebas: timestamp + pid, sin dependencias.
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        now as u128
    }

    #[test]
    fn builds_expected_argv() {
        let dir = temp_dir("argv");
        let log = dir.join("args.log");
        let bat = dir.join("ssh.bat");
        std::fs::write(
            &bat,
            format!(
                "@echo off\r\necho %* > \"{}\"\r\necho {{\"ok\":true,\"data\":{{\"ok\":true}}}}\r\n",
                log.display()
            ),
        )
        .unwrap();

        let out = run_ssh_timeout(
            bat.to_str().unwrap(),
            "pi",
            "emustream",
            &["status", "--json"],
            5,
        )
        .unwrap();
        assert_eq!(out.code, 0);
        assert!(out.stdout.contains("\"ok\":true"));

        let logged = std::fs::read_to_string(&log).unwrap();
        assert!(
            logged.contains("emustream@pi"),
            "falta el usuario/host en: {logged}"
        );
        assert!(
            logged.contains("emustreamctl status --json"),
            "falta el comando emustreamctl en: {logged}"
        );
        assert!(
            logged.contains("BatchMode=yes"),
            "falta BatchMode en: {logged}"
        );
    }

    #[test]
    fn parses_json_envelope() {
        let dir = temp_dir("parse");
        let bat = fake_ssh(
            &dir,
            r#"echo {"ok":true,"data":{"pi_online":true},"ts":"2026-12-26T13:15:00+01:00"}"#,
            0,
        );
        let out = run_ssh_timeout(bat.to_str().unwrap(), "pi", "emustream", &[], 5).unwrap();
        let envelope = classify(out).unwrap();
        assert_eq!(envelope["data"]["pi_online"], true);
    }

    #[test]
    fn exit_3_maps_to_not_paired() {
        let dir = temp_dir("exit3");
        let bat = fake_ssh(
            &dir,
            r#"echo {"ok":false,"error":{"code":"not_paired","message":"No emparejado","retryable":false}}"#,
            3,
        );
        let out = run_ssh_timeout(bat.to_str().unwrap(), "pi", "emustream", &[], 5).unwrap();
        let err = classify(out).unwrap_err();
        assert_eq!(err.code, "not_paired");
        assert!(err.message.contains("emparej"), "mensaje: {}", err.message);
    }

    #[test]
    fn exit_4_without_json_maps_to_dependency_unavailable() {
        let dir = temp_dir("exit4");
        let bat = fake_ssh(&dir, "echo laptop no responde", 4);
        let out = run_ssh_timeout(bat.to_str().unwrap(), "pi", "emustream", &[], 5).unwrap();
        let err = classify(out).unwrap_err();
        assert_eq!(err.code, "dependency_unavailable");
        assert!(err.message.contains("dependencia"), "mensaje: {}", err.message);
    }

    #[test]
    fn exit_6_maps_to_validation_error() {
        let dir = temp_dir("exit6");
        let bat = fake_ssh(&dir, "echo bad", 6);
        let out = run_ssh_timeout(bat.to_str().unwrap(), "pi", "emustream", &[], 5).unwrap();
        let err = classify(out).unwrap_err();
        assert_eq!(err.code, "validation_error");
    }

    #[test]
    fn timeout_returns_unreachable() {
        let dir = temp_dir("timeout");
        let bat = dir.join("ssh.bat");
        std::fs::write(&bat, "@echo off\r\nping -n 4 127.0.0.1 >nul\r\n").unwrap();
        let err = run_ssh_timeout(bat.to_str().unwrap(), "pi", "emustream", &[], 1).unwrap_err();
        assert_eq!(err.code, "ssh_unreachable");
        assert!(err.message.contains("timeout"), "mensaje: {}", err.message);
    }

    #[test]
    fn accepts_array_and_object_shapes() {
        let dir = temp_dir("array");
        let bat = fake_ssh(
            &dir,
            "echo {\"ok\":true,\"data\":[{\"id\":1,\"name\":\"A\"}]}",
            0,
        );
        let out = run_ssh_timeout(bat.to_str().unwrap(), "pi", "emustream", &[], 5).unwrap();
        let envelope = classify(out).unwrap();
        let data = data_value(&envelope).unwrap();
        let arr = array_field(data, &["games", "items"]).unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["name"], "A");
    }
}