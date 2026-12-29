//! Sanitización de logs antes de enviarlos al PC (contrato PROTOCOL.md).
//!
//! Sustituye valores de contraseñas/tokens/claves y URLs con usuario/contraseña
//! por `[redacted]`, y cuenta cuántos reemplazos hizo. Si algo no se puede
//! sanitizar, el servicio no lo envía; aquí siempre se devuelve una versión
//! limpia aunque se preserve texto no sensible.

const KEYWORDS: &[&str] = &[
    "api_key", "apikey", "password", "passwd", "secret", "token", "ssid", "psk", "key",
];

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn boundary_before(input: &str, idx: usize) -> bool {
    if idx == 0 {
        return true;
    }
    match input[..idx].chars().next_back() {
        Some(c) => !is_word_char(c),
        None => true,
    }
}

fn boundary_after(input: &str, idx: usize) -> bool {
    match input[idx..].chars().next() {
        Some(c) => !is_word_byte(c as u8),
        None => true,
    }
}

fn sanitize_key_values(input: &str) -> (String, usize) {
    let mut out = String::with_capacity(input.len() + 16);
    let mut count = 0usize;
    let mut i = 0usize;

    while i < input.len() {
        // Busca el primer keyword en un límite de palabra, en mayúsculas/minúsculas.
        let mut found: Option<(&str, usize, usize)> = None;
        let mut probe = i;
        while probe < input.len() {
            if boundary_before(input, probe) {
                for kw in KEYWORDS {
                    if input.is_char_boundary(probe)
                        && boundary_before(input, probe)
                        && input[probe..].len() >= kw.len()
                        && input.is_char_boundary(probe + kw.len())
                        && input[probe..probe + kw.len()].eq_ignore_ascii_case(kw)
                        && boundary_after(input, probe + kw.len())
                    {
                        found = Some((kw, probe, probe + kw.len()));
                        break;
                    }
                }
            }
            if found.is_some() {
                break;
            }
            let ch = input[probe..].chars().next().expect("char válido");
            probe += ch.len_utf8();
        }

        let Some((_kw, start, end)) = found else {
            out.push_str(&input[i..]);
            break;
        };

        out.push_str(&input[i..start]);
        let mut j = end;

        // Sepador : o = (con espacios opcionales).
        while j < input.len() && input.as_bytes()[j].is_ascii_whitespace() {
            j += 1;
        }
        if j < input.len() && (input.as_bytes()[j] == b':' || input.as_bytes()[j] == b'=') {
            j += 1;
            while j < input.len() && input.as_bytes()[j].is_ascii_whitespace() {
                j += 1;
            }
            let quote_open = if j < input.len()
                && (input.as_bytes()[j] == b'"' || input.as_bytes()[j] == b'\'')
            {
                j += 1;
                true
            } else {
                false
            };
            let value_start = j;
            while j < input.len() {
                let b = input.as_bytes()[j];
                if b == b'"' || b == b'\'' || b.is_ascii_whitespace() {
                    break;
                }
                j += 1;
            }
            if j > value_start {
                out.push_str(&input[start..end]);
                out.push_str("=[redacted]");
                count += 1;
                if quote_open
                    && j < input.len()
                    && (input.as_bytes()[j] == b'"' || input.as_bytes()[j] == b'\'')
                {
                    j += 1;
                }
                i = j;
                continue;
            }
        }

        // No es una asignación (p. ej. «la key del mando»): se conserva la palabra.
        out.push_str(&input[start..end]);
        i = end;
    }

    (out, count)
}

fn sanitize_urls(input: &str) -> (String, usize) {
    if !input.contains("://") {
        return (input.to_string(), 0);
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    let mut count = 0usize;

    while let Some(pos) = rest.find("://") {
        let before = &rest[..pos];
        let after_start = pos + 3;
        let after = &rest[after_start..];
        let end = after
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ')' | '>' | ';'))
            .unwrap_or(after.len());
        let authority = &after[..end];
        let tail = &after[end..];

        if let Some(at) = authority.rfind('@') {
            out.push_str(before);
            out.push_str("://[redacted]@");
            out.push_str(&authority[at + 1..]);
            out.push_str(tail);
            count += 1;
        } else {
            out.push_str(before);
            out.push_str("://");
            out.push_str(authority);
            out.push_str(tail);
        }
        rest = tail;
    }

    if count == 0 {
        (input.to_string(), 0)
    } else {
        (out, count)
    }
}

/// Sanitiza un texto para envío. Devuelve `(texto_limpio, n_reemplazos)`.
pub fn sanitize_logs(input: &str) -> (String, usize) {
    let (kv, n1) = sanitize_key_values(input);
    let (urls, n2) = sanitize_urls(&kv);
    (urls, n1 + n2)
}

#[cfg(test)]
mod tests {
    use super::sanitize_logs;

    #[test]
    fn redacts_secrets_and_urls() {
        let input = "login password=hunter2 token: abc123 key=\"xyz\" \
                     ssid=MyNet psk=sec SSID=OTHER and https://user:s3cret@example.com/a?b=c";
        let (clean, count) = sanitize_logs(input);
        assert!(count >= 5, "se esperaban varios reemplazos, got {count}");
        for secret in ["hunter2", "abc123", "xyz", "sec", "OTHER", "s3cret"] {
            assert!(!clean.contains(secret), "queda {secret}: {clean}");
        }
        assert!(clean.contains("[redacted]"));
        assert!(clean.contains("https://[redacted]@example.com/a?b=c"));
    }

    #[test]
    fn leaves_plain_text_alone() {
        let (clean, count) = sanitize_logs("arrancar emulador; señal OK; 1280x720");
        assert_eq!(count, 0);
        assert_eq!(clean, "arrancar emulador; señal OK; 1280x720");
    }
}
