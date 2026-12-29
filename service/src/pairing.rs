//! Emparejamiento Ed25519 + token de una vez.
//!
//! La Pi guarda la clave pública del PC (o del panel) y el hash del token; la
//! clave privada la genera `pair generate` y se escribe en `pairing/client_key.json`
//! con permiso 0600 para que el panel la importe. El token de 8 caracteres se usa
//! una vez y caduca en 10 minutos. Los comandos restringidos exigen `paired`.

use std::path::PathBuf;

use ed25519_dalek::{SigningKey, VerifyingKey};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config::{write_private, Paths};
use crate::error::{EmuError, Result};
use crate::sanitize::{pairing_code, random_token};
use crate::util::{hex_decode, hex_encode, now_rfc3339};

/// Vida útil del código de emparejamiento (10 minutos).
pub const PENDING_TTL_SECS: i64 = 600;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingToken {
    pub code_sha256: String,
    pub created_at: String,
    pub expires_at: String,
    pub expires_epoch: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicKeyEntry {
    pub fingerprint: String,
    pub key: String,
    pub label: String,
    pub added_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Pairing {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub paired: bool,
    #[serde(default)]
    pub keys: Vec<PublicKeyEntry>,
    #[serde(default)]
    pub pending: Option<PendingToken>,
    #[serde(default)]
    pub approved_at: Option<String>,
}

impl Pairing {
    pub fn load(paths: &Paths) -> Result<Self> {
        let file = paths.pairing_file();
        match std::fs::read_to_string(&file) {
            Ok(text) if text.trim().is_empty() => Ok(Self::default()),
            Ok(text) => serde_json::from_str(&text)
                .map(Some)
                .map_err(|e| {
                    crate::error::EmuError::internal(format!(
                        "emparejamiento inválido en {}: {e}",
                        file.display()
                    ))
                })
                .map(Option::unwrap),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(crate::error::EmuError::internal(format!(
                "no se pudo leer {}: {e}",
                file.display()
            ))),
        }
    }

    pub fn save(&self, paths: &Paths) -> Result<()> {
        let file = paths.pairing_file();
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| {
            crate::error::EmuError::internal(format!(
                "no se pudo serializar el emparejamiento: {e}"
            ))
        })?;
        write_private(&file, &bytes)
    }

    pub fn is_paired(&self) -> bool {
        self.paired && !self.keys.is_empty()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct GeneratedPairing {
    pub pubkey: String,
    pub fingerprint: String,
    pub code: String,
    pub expires_at: String,
    pub private_key_file: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PairingStatus {
    pub paired: bool,
    pub keys: Vec<PublicKeyEntry>,
    pub pending: bool,
    pub pending_expires_at: Option<String>,
    pub approved_at: Option<String>,
    pub client_key_file: Option<String>,
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let out = hasher.finalize();
    let mut s = String::with_capacity(64);
    for b in out {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn fingerprint_of(pubkey: &[u8; 32]) -> String {
    sha256_hex(pubkey)
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Valida una clave pública Ed25519 en hex (64 caracteres) y devuelve sus bytes.
pub fn parse_pubkey(hex_key: &str) -> Result<[u8; 32]> {
    let bytes = hex_decode(hex_key.trim())
        .ok_or_else(|| EmuError::validation("la clave pública debe ser hex de 64 caracteres"))?;
    let key: [u8; 32] = bytes
        .try_into()
        .map_err(|_| EmuError::validation("la clave pública debe tener 32 bytes"))?;
    VerifyingKey::from_bytes(&key)
        .map_err(|_| EmuError::validation("la clave pública no es un punto Ed25519 válido"))?;
    Ok(key)
}

/// Genera un par de claves para el cliente, un código de una vez y el pendiente.
/// La clave privada se escribe en `data_dir/pairing/client_key.json` (0600).
pub fn generate(paths: &Paths) -> Result<GeneratedPairing> {
    paths.ensure_dirs()?;
    let signing = SigningKey::generate(&mut OsRng);
    let vk = signing.verifying_key();
    let pubkey = vk.to_bytes();
    let fingerprint = fingerprint_of(&pubkey);

    let mut pending = Pairing::default();
    pending.version = 1;
    let code = pairing_code();
    let now = chrono::Utc::now();
    let expires = now + chrono::Duration::seconds(PENDING_TTL_SECS);
    pending.pending = Some(PendingToken {
        code_sha256: sha256_hex(code.as_bytes()),
        created_at: now.to_rfc3339(),
        expires_at: expires.to_rfc3339(),
        expires_epoch: expires.timestamp(),
    });
    pending.save(paths)?;

    let private_key_file = paths.pairing_dir().join("client_key.json");
    let private_hex = hex_encode(&signing.to_bytes());
    write_private(
        &private_key_file,
        format!("{{\"key_hex\":\"{private_hex}\",\"fingerprint\":\"{fingerprint}\"}}\n").as_bytes(),
    )?;

    Ok(GeneratedPairing {
        pubkey: hex_encode(&pubkey),
        fingerprint,
        code,
        expires_at: pending.pending.as_ref().unwrap().expires_at.clone(),
        private_key_file: private_key_file.display().to_string(),
        note: "Clave privada escrita con permiso 0600 para el panel; el código se usa una vez."
            .to_string(),
    })
}

/// Aprueba una clave pública y consume el código de una vez.
pub fn approve(paths: &Paths, pubkey_hex: &str, token: &str) -> Result<Pairing> {
    let key = parse_pubkey(pubkey_hex)?;
    let fingerprint = fingerprint_of(&key);
    let mut pairing = Pairing::load(paths)?;

    let pending = pairing.pending.clone().ok_or_else(|| {
        EmuError::validation("no hay código de emparejamiento pendiente; ejecuta pair generate")
    })?;
    if pending.expires_epoch < chrono::Utc::now().timestamp() {
        return Err(EmuError::validation(
            "el código de emparejamiento caducó; ejecuta pair generate de nuevo",
        ));
    }
    if !constant_time_eq(&sha256_hex(token.as_bytes()), &pending.code_sha256) {
        return Err(EmuError::validation("código de emparejamiento incorrecto"));
    }

    if !pairing.keys.iter().any(|k| k.fingerprint == fingerprint) {
        pairing.keys.push(PublicKeyEntry {
            fingerprint: fingerprint.clone(),
            key: hex_encode(&key),
            label: "panel".to_string(),
            added_at: now_rfc3339(),
        });
    }
    pairing.paired = true;
    pairing.approved_at = Some(now_rfc3339());
    pairing.pending = None;
    pairing.save(paths)?;
    Ok(pairing)
}

pub fn status(paths: &Paths) -> Result<PairingStatus> {
    let pairing = Pairing::load(paths)?;
    let client_key_file = paths.pairing_dir().join("client_key.json");
    let pending_expiry = pairing.pending.as_ref().map(|p| p.expires_at.clone());
    Ok(PairingStatus {
        paired: pairing.is_paired(),
        keys: pairing.keys.clone(),
        pending: pairing.pending.is_some(),
        pending_expires_at: pending_expiry,
        approved_at: pairing.approved_at.clone(),
        client_key_file: if client_key_file.exists() {
            Some(client_key_file.display().to_string())
        } else {
            None
        },
    })
}

/// Falla con código 3 si no hay emparejamiento válido.
pub fn require_paired(paths: &Paths) -> Result<()> {
    let pairing = Pairing::load(paths)?;
    if pairing.is_paired() {
        Ok(())
    } else if pairing.pending.is_some() {
        Err(EmuError::not_paired(
            "hay un emparejamiento pendiente; aprueba el código con `pair approve`",
        ))
    } else {
        Err(EmuError::not_paired(
            "no emparejado: ejecuta `pair generate` en la Pi y `pair approve` en el panel",
        ))
    }
}

/// Token aleatorio para el panel (no el código de emparejamiento).
pub fn panel_token() -> String {
    random_token(32)
}

/// Ruta del archivo de clave privada del cliente (para el panel).
pub fn client_key_path(paths: &Paths) -> PathBuf {
    paths.pairing_dir().join("client_key.json")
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
            std::env::temp_dir().join(format!("emustream-pair-{}", crate::util::unique_test_tag()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("etc/emustream")).unwrap();
        std::fs::write(
            base.join("etc/emustream/config.toml"),
            "[pi]\ndata_dir = \"/var/lib/emustream\"\n",
        )
        .unwrap();
        let paths = Paths::load(Some(base.clone()), None).unwrap();
        paths.ensure_dirs().unwrap();
        (TempDir(base), paths)
    }

    fn now_epoch_safe() -> i64 {
        crate::util::now_epoch()
    }

    #[test]
    fn generate_approve_status_roundtrip() {
        let (_t, paths) = test_paths();
        let generated = generate(&paths).unwrap();
        assert_eq!(generated.pubkey.len(), 64);
        assert_eq!(generated.code.len(), 8);
        assert!(generated.fingerprint.len() == 64);

        let before = status(&paths).unwrap();
        assert!(!before.paired);
        assert!(before.pending);

        let pairing = approve(&paths, &generated.pubkey, &generated.code).unwrap();
        assert!(pairing.paired);
        assert_eq!(pairing.keys.len(), 1);
        assert!(!pairing.pending.is_some());

        let after = status(&paths).unwrap();
        assert!(after.paired);
        assert_eq!(after.keys.len(), 1);
        assert_eq!(after.keys[0].fingerprint, generated.fingerprint);
    }

    #[test]
    fn wrong_token_is_validation() {
        let (_t, paths) = test_paths();
        let generated = generate(&paths).unwrap();
        let err = approve(&paths, &generated.pubkey, "AAAAAAAA").unwrap_err();
        assert_eq!(err.exit_code(), 6);
    }

    #[test]
    fn invalid_pubkey_is_validation() {
        let (_t, paths) = test_paths();
        let generated = generate(&paths).unwrap();
        let err = approve(&paths, "zz", &generated.code).unwrap_err();
        assert_eq!(err.exit_code(), 6);
    }

    #[test]
    fn expired_token_is_validation() {
        let (_t, paths) = test_paths();
        let generated = generate(&paths).unwrap();
        let mut pairing = Pairing::load(&paths).unwrap();
        let mut pending = pairing.pending.clone().unwrap();
        pending.expires_epoch = chrono::Utc::now().timestamp() - 1;
        pending.expires_at = "2020-01-01T00:00:00+00:00".to_string();
        pairing.pending = Some(pending);
        pairing.save(&paths).unwrap();
        let err = approve(&paths, &generated.pubkey, &generated.code).unwrap_err();
        assert_eq!(err.exit_code(), 6);
        assert!(err.message.contains("caducó"));
    }

    #[test]
    fn require_paired_fails_before_and_passes_after() {
        let (_t, paths) = test_paths();
        assert!(require_paired(&paths).is_err());
        let generated = generate(&paths).unwrap();
        approve(&paths, &generated.pubkey, &generated.code).unwrap();
        assert!(require_paired(&paths).is_ok());
    }

    #[test]
    fn pubkey_roundtrip_and_fingerprint_stable() {
        let (_t, paths) = test_paths();
        let a = generate(&paths).unwrap();
        let key = parse_pubkey(&a.pubkey).unwrap();
        assert_eq!(hex_encode(&key), a.pubkey);
        assert_eq!(fingerprint_of(&key), a.fingerprint);
    }

    #[test]
    fn token_is_random() {
        let a = panel_token();
        let b = panel_token();
        assert_eq!(a.len(), 43);
        assert_ne!(a, b);
    }
}
