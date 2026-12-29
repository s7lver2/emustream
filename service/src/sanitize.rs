//! Redacción de secretos antes de enviar logs o avisos por la red.
//!
//! Regla del contrato (`docs/PROTOCOL.md`, "Seguridad y privacidad"): se sustituyen
//! por `[redacted]` los valores de `password`, `passwd`, `secret`, `token`, `key`,
//! SSID/PSK y las URLs con credenciales, y se devuelve el número de reemplazos.
//! El llamador decide qué hacer si algo no se pudo redactar: aquí la función es
//! total (no falla por partes) y el llamador guarda localmente y avisa por otra vía.

use base64::engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD};
use base64::Engine as _;
use rand::RngCore;
use serde_json::Value;

/// Marcador que se inserta donde había un secreto.
pub const REDACTED: &str = "[redacted]";

/// Claves de configuración que nunca deben aparecer en un log.
const SECRET_KEYS: &[&str] = &[
    "password",
    "passwd",
    "pass",
    "secret",
    "token",
    "access_token",
    "refresh_token",
    "authorization",
    "api_key",
    "apikey",
    "private_key",
    "client_secret",
    "psk",
    "ssid",
    "wifipassword",
    "wifi_password",
    "wifi_psk",
];

/// Longitud mínima del valor para redactar (evita romper palabras cortas).
const MIN_SECRET_LEN: usize = 4;

/// Resultado de una sanitización: texto limpio y cuántos valores se taparon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sanitized {
    pub text: String,
    pub replacements: usize,
}

impl Sanitized {
    pub fn clean(&self) -> &str {
        &self.text
    }
}

/// Sanitiza texto plano (logs, mensajes, salida de comandos).
pub fn sanitize_text(input: &str) -> Sanitized {
    let mut replacements = 0usize;

    // 1) URLs con userinfo: primero, para no dejar la contraseña dentro de la URL.
    let mut text = redact_url_userinfo(input, &mut replacements);

    // 2) Pares `clave: valor` / `clave = valor`.
    text = redact_pairs(&text, &mut replacements);

    // 3) Cadenas base64 que decodifican a un secreto conocido (token pegado en log).
    text = redact_base64_secrets(&text, &mut replacements);

    Sanitized { text, replacements }
}

/// Redacta `usuario:contraseña@host` dentro de URLs (`scheme://...`).
fn redact_url_userinfo(input: &str, replacements: &mut usize) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    loop {
        let Some(scheme_pos) = rest.find("://") else {
            out.push_str(rest);
            break;
        };
        let after = &rest[scheme_pos + 3..];
        let authority_end = after
            .find(|c| matches!(c, '/' | '?' | '#'))
            .map(|i| scheme_pos + 3 + i)
            .unwrap_or(rest.len());
        let authority = &rest[scheme_pos + 3..authority_end];
        if let Some(at) = authority.rfind('@') {
            let userinfo = &authority[..at];
            if userinfo.contains(':') {
                let user = userinfo.split(':').next().unwrap_or("");
                let mut new_authority = String::new();
                new_authority.push_str(user);
                new_authority.push(':');
                new_authority.push_str(REDACTED);
                new_authority.push('@');
                new_authority.push_str(&authority[at + 1..]);
                out.push_str(&rest[..scheme_pos + 3]);
                out.push_str(&new_authority);
                *replacements += 1;
                rest = &rest[authority_end..];
                continue;
            }
        }
        out.push_str(&rest[..authority_end]);
        rest = &rest[authority_end..];
    }
    out
}

/// Redacta pares clave/valor. Recorre el texto una sola vez, conservando todo lo
/// que no sea un secreto y avanzando desde el valor ya procesado.
fn redact_pairs(input: &str, replacements: &mut usize) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some((_ks, _ke, vs, ve, quoted)) = find_key_value(rest) {
        out.push_str(&rest[..vs]);
        let raw = &rest[vs..ve];
        let scalar = raw.trim_matches(|c| c == '"' || c == '\'');
        let redact = scalar.len() >= MIN_SECRET_LEN && !scalar.chars().all(char::is_whitespace);
        if redact {
            if quoted {
                let quote = raw.chars().next().unwrap_or('"');
                out.push(quote);
                out.push_str(REDACTED);
                out.push(quote);
            } else {
                out.push_str(REDACTED);
            }
            *replacements += 1;
        } else {
            out.push_str(raw);
        }
        rest = &rest[ve..];
    }
    out.push_str(rest);
    out
}

/// Localiza `clave: valor` o `clave = valor` para claves sensibles.
/// Devuelve (inicio_clave, fin_clave, inicio_valor, fin_valor, entre_comillas).
fn find_key_value(text: &str) -> Option<(usize, usize, usize, usize, bool)> {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if !text.is_char_boundary(i) {
            i += 1;
            continue;
        }
        let before_ok = i == 0
            || (!bytes[i - 1].is_ascii_alphanumeric()
                && bytes[i - 1] != b'_'
                && bytes[i - 1] != b'-');
        if !before_ok {
            i += 1;
            continue;
        }
        let start = i;
        let mut key_start = i;
        let mut key_end = i;
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            // Claves JSON entrecomilladas: "password": valor
            let q = bytes[i];
            let mut k = i + 1;
            while k < bytes.len() && bytes[k] != q {
                k += 1;
            }
            if k >= bytes.len() {
                i += 1;
                continue;
            }
            key_start = i + 1;
            key_end = k;
            i = k + 1;
        } else {
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
            {
                i += 1;
            }
            key_end = i;
        }
        if !text.is_char_boundary(key_end) {
            let mut b = key_end;
            while b > start && !text.is_char_boundary(b) {
                b -= 1;
            }
            key_end = b;
            i = b.max(start);
        }
        let key = &text[key_start..key_end];
        if !is_secret_key(key) {
            i = i.max(start + 1);
            continue;
        }
        let mut j = i;
        while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
            j += 1;
        }
        if j >= bytes.len() || (bytes[j] != b':' && bytes[j] != b'=') {
            i = j.max(start + 1);
            continue;
        }
        j += 1; // separador
        while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
            j += 1;
        }
        if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
            let quote = bytes[j];
            let content_start = j + 1;
            let mut k = content_start;
            while k < bytes.len() && bytes[k] != quote {
                k += 1;
            }
            if k >= bytes.len() {
                // Comilla sin cerrar: no se redacta a medias.
                i = content_start;
                continue;
            }
            let value_end = k; // excluye la comilla de cierre
            return Some((start, i, content_start, value_end + 1, true));
        }
        let value_start = j;
        while j < bytes.len() {
            let b = bytes[j];
            if b == b' ' || b == b'\t' || b == b',' || b == b';' || b == b'\n' || b == b'\r' {
                break;
            }
            j += 1;
        }
        if j == value_start {
            // Sin valor: nada que tapar.
            i = j;
            continue;
        }
        return Some((start, i, value_start, j, false));
    }
    None
}

fn is_secret_key(key: &str) -> bool {
    let normalized: String = key
        .chars()
        .map(|c| if c == '-' { '_' } else { c })
        .collect::<String>()
        .to_ascii_lowercase();
    SECRET_KEYS.iter().any(|k| *k == normalized)
}

/// Redacta blobs base64 que, al decodificarlos, contienen un secreto conocido.
fn redact_base64_secrets(input: &str, replacements: &mut usize) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some((start, end)) = next_b64_run(rest) {
        if end <= start {
            out.push_str(rest);
            break;
        }
        let candidate = &rest[start..end];
        let decoded = B64.decode(candidate).ok();
        let secret = decoded
            .as_deref()
            .and_then(|d| String::from_utf8(d.to_vec()).ok())
            .filter(|s| {
                s.len() >= MIN_SECRET_LEN
                    && (is_secret_word(s) || s.contains("password") || s.contains("token"))
            });
        if secret.is_some() {
            out.push_str(&rest[..start]);
            out.push_str(REDACTED);
            rest = &rest[end..];
            *replacements += 1;
        } else {
            out.push_str(&rest[..end]);
            rest = &rest[end..];
        }
    }
    out.push_str(rest);
    out
}

/// Primer run de caracteres base64 en `rest`.
fn next_b64_run(rest: &str) -> Option<(usize, usize)> {
    let bytes = rest.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && !is_b64_byte(bytes[i]) {
        i += 1;
    }
    if i == bytes.len() {
        return None;
    }
    let start = i;
    while i < bytes.len() && is_b64_byte(bytes[i]) {
        i += 1;
    }
    Some((start, i))
}

fn is_b64_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'='
}

fn is_secret_word(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    SECRET_KEYS.iter().any(|k| lower.contains(k))
}

/// Sanitiza un valor JSON recorriendo claves sensibles y cadenas.
pub fn sanitize_value(value: &mut Value) -> usize {
    let mut replacements = 0;
    sanitize_value_inner(value, &mut replacements);
    replacements
}

fn sanitize_value_inner(value: &mut Value, replacements: &mut usize) {
    match value {
        Value::Object(map) => {
            let keys: Vec<String> = map.keys().cloned().collect();
            for key in keys {
                if is_secret_key(&key) || key.eq_ignore_ascii_case("ssid") {
                    if let Some(v) = map.get_mut(&key) {
                        if let Value::String(s) = v {
                            if !s.is_empty() {
                                *s = REDACTED.to_string();
                                *replacements += 1;
                            }
                        }
                    }
                } else if let Some(v) = map.get_mut(&key) {
                    sanitize_value_inner(v, replacements);
                }
            }
            for (_, v) in map.iter_mut() {
                if let Value::String(s) = v {
                    let sanitized = sanitize_text(s);
                    if sanitized.replacements > 0 {
                        *s = sanitized.text;
                        *replacements += 1;
                    }
                }
            }
        }
        Value::Array(arr) => {
            for item in arr.iter_mut() {
                sanitize_value_inner(item, replacements);
            }
        }
        Value::String(s) => {
            let sanitized = sanitize_text(s);
            if sanitized.replacements > 0 {
                *s = sanitized.text;
                *replacements += 1;
            }
        }
        _ => {}
    }
}

/// Genera un token aleatorio (base64url sin padding, 32 bytes).
pub fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(&buf)
}

/// Genera un código de emparejamiento legible (sin caracteres ambiguos).
pub fn pairing_code() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut buf = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut buf);
    let mut out = String::with_capacity(8);
    for b in buf {
        out.push(ALPHABET[(b as usize) % ALPHABET.len()] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_password_variants() {
        let s = sanitize_text("password: superSecret12 secret: hunter2 token=abc1234");
        assert_eq!(s.replacements, 3);
        assert!(!s.text.contains("superSecret12"));
        assert!(!s.text.contains("hunter2"));
        assert!(!s.text.contains("abc1234"));
        assert!(s.text.contains("password:"));
    }

    #[test]
    fn redacts_quoted_and_json_values() {
        let s = sanitize_text(r#"{"password":"p@ssw0rd","name":"x"}"#);
        assert_eq!(s.replacements, 1);
        assert!(!s.text.contains("p@ssw0rd"));
        assert!(s.text.contains("\"name\""));
    }

    #[test]
    fn redacts_ssid_and_psk() {
        let s = sanitize_text("ssid: Casa-Ella\npsk=0123456789abcdef\nSSID:\"Red Privada\"");
        assert_eq!(s.replacements, 3);
        assert!(!s.text.contains("Casa-Ella"));
        assert!(!s.text.contains("0123456789abcdef"));
        assert!(!s.text.contains("Red Privada"));
    }

    #[test]
    fn redacts_url_with_userinfo() {
        let s = sanitize_text("connect to smb://user:Passw0rd@nas/share/file.txt now");
        assert_eq!(s.replacements, 1);
        assert!(!s.text.contains("Passw0rd"));
        assert!(s.text.contains("smb://"));
        assert!(s.text.contains("nas/share"));
    }

    #[test]
    fn redacts_base64_token() {
        let raw = b"token=abcdef1234567890abcdef1234567890";
        let b64 = B64.encode(raw);
        let s = sanitize_text(&format!("payload {b64} end"));
        assert_eq!(s.replacements, 1);
        assert!(!s.text.contains(&b64));
    }

    #[test]
    fn keeps_normal_text() {
        let s = sanitize_text("Juego 7 lanzado a las 13:15:00 sin errores");
        assert_eq!(s.replacements, 0);
        assert_eq!(s.text, "Juego 7 lanzado a las 13:15:00 sin errores");
    }

    #[test]
    fn sanitizes_json_values_and_counts() {
        let mut v = serde_json::json!({
        "message": "token=abc123def456",
                    "nested": {"password": "s3cr3tvalue"},
                    "items": ["Authorization: Bearer abcdef1234567890"]
                });
        let n = sanitize_value(&mut v);
        assert!(n >= 3);
        assert_eq!(v["nested"]["password"], "[redacted]");
        assert!(!v["message"].as_str().unwrap().contains("abc123def456"));
    }

    #[test]
    fn token_generation_has_entropy() {
        let a = random_token(32);
        let b = random_token(32);
        assert_eq!(a.len(), 43);
        assert_ne!(a, b);
        assert!(a
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    }

    #[test]
    fn pairing_code_uses_unambiguous_alphabet() {
        for _ in 0..50 {
            let c = pairing_code();
            assert_eq!(c.len(), 8);
            assert!(c
                .chars()
                .all(|ch| "ABCDEFGHJKLMNPQRSTUVWXYZ23456789".contains(ch)));
        }
    }
}
