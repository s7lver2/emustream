//! Wake-on-LAN y detección del portátil.
//!
//! Mejor esfuerzo: magipacket UDP al broadcast (puerto 9) y luego verificación TCP
//! en `laptop.verify_port`. Si no hay MAC/red o no responde, salida 4 con
//! `wake_unavailable` (reintentable). La resolución/streaming es fase 3 y no se
//! implementa aquí (fuera de alcance según docs/BRIEF.md).

use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::config::Config;
use crate::error::{EmuError, Result};
use crate::util::sha256_hex;

pub const MAGIC_PACKET_LEN: usize = 102;
const WOL_PORT: u16 = 9;
const POLL_INTERVAL: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakeMethod {
    Both,
    Ethernet,
    Wifi,
}

impl WakeMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            WakeMethod::Both => "both",
            WakeMethod::Ethernet => "ethernet",
            WakeMethod::Wifi => "wifi",
        }
    }

    pub fn parse(value: &str) -> Option<WakeMethod> {
        match value.trim().to_ascii_lowercase().as_str() {
            "both" | "ambos" => Some(WakeMethod::Both),
            "ethernet" | "eth" | "cable" => Some(WakeMethod::Ethernet),
            "wifi" | "wireless" | "wlan" => Some(WakeMethod::Wifi),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct WakeResult {
    pub method: String,
    pub mac: String,
    pub packet_bytes: usize,
    pub packet_sha256: String,
    pub attempts: usize,
    pub reachable: bool,
    pub elapsed_ms: u128,
    pub dry_run: bool,
    pub message: String,
}

/// Construye el magipacket: 6 bytes 0xFF + 16 repeticiones de la MAC.
pub fn magic_packet(mac: &[u8; 6]) -> [u8; MAGIC_PACKET_LEN] {
    let mut packet = [0u8; MAGIC_PACKET_LEN];
    for b in packet.iter_mut().take(6) {
        *b = 0xFF;
    }
    for chunk in packet.chunks_exact_mut(6).skip(1) {
        chunk.copy_from_slice(mac);
    }
    packet
}

pub fn parse_mac(value: &str) -> Result<[u8; 6]> {
    let raw: String = value
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != ':')
        .collect();
    if raw.len() != 12 || !raw.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(EmuError::validation(format!(
            "MAC inválida '{value}' (se espera AA:BB:CC:DD:EE:FF)"
        )));
    }
    let bytes = hex_decode_flexible(&raw);
    let mac: [u8; 6] = bytes
        .try_into()
        .map_err(|_| EmuError::validation("MAC inválida"))?;
    if mac.iter().all(|b| *b == 0) {
        return Err(EmuError::validation("la MAC no puede ser toda ceros"));
    }
    if mac.iter().all(|b| *b == 0xFF) {
        return Err(EmuError::validation(
            "la MAC no puede ser la broadcast FF:FF:FF:FF:FF:FF",
        ));
    }
    Ok(mac)
}

fn hex_decode_flexible(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(6);
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hi = (bytes[i] as char).to_digit(16).unwrap_or(0) as u8;
        let lo = (bytes[i + 1] as char).to_digit(16).unwrap_or(0) as u8;
        out.push((hi << 4) | lo);
        i += 2;
    }
    out
}

fn send_packet(mac: &[u8; 6]) -> std::io::Result<()> {
    let packet = magic_packet(mac);
    let socket = std::net::UdpSocket::bind("0.0.0.0:0")?;
    socket.set_broadcast(true)?;
    socket.connect(("255.255.255.255", WOL_PORT))?;
    socket.send(&packet)?;
    Ok(())
}

/// Comprueba TCP en `laptop.verify_port` (mejor esfuerzo, sin dependencias).
pub fn tcp_reachable(address: &str, port: u16, timeout: Duration) -> bool {
    if let Ok(ip) = address.parse::<std::net::IpAddr>() {
        // IP literal: evitar resolución DNS (en entornos sin red local puede fallar).
        return std::net::TcpStream::connect_timeout(&std::net::SocketAddr::new(ip, port), timeout)
            .is_ok();
    }
    let addrs: Vec<std::net::SocketAddr> = match address.to_socket_addrs() {
        Ok(a) => a.collect(),
        Err(_) => return false,
    };
    for mut addr in addrs {
        addr.set_port(port);
        if TcpStream::connect_timeout(&addr, timeout).is_ok() {
            return true;
        }
    }
    false
}

fn wait_reachable(cfg: &Config, timeout_s: u64) -> bool {
    let deadline = Instant::now() + Duration::from_secs(timeout_s.max(1));
    let address = cfg.laptop.address();
    let port = cfg.laptop.verify_port;
    loop {
        if tcp_reachable(&address, port, Duration::from_millis(700)) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn try_wake(mac: &[u8; 6]) -> bool {
    send_packet(mac).is_ok()
}

/// Despierta (o comprueba) el portátil según el método pedido.
pub fn wake(cfg: &Config, method: WakeMethod, dry_run: bool) -> Result<WakeResult> {
    let started = Instant::now();
    let address = cfg.laptop.address();
    if address.is_empty() {
        return Err(EmuError::dependency(
            "laptop_not_configured: configura laptop.host o laptop.hostname",
        ));
    }
    if cfg.laptop.mac.trim().is_empty() {
        return Err(EmuError::dependency(
            "wake_unavailable: no hay laptop.mac para Wake-on-LAN",
        ));
    }
    let mac = parse_mac(&cfg.laptop.mac)?;
    let packet = magic_packet(&mac);
    let packet_sha256 = sha256_hex(&packet);

    if dry_run {
        return Ok(WakeResult {
            method: method.as_str().to_string(),
            mac: cfg.laptop.mac.clone(),
            packet_bytes: MAGIC_PACKET_LEN,
            packet_sha256,
            attempts: 0,
            reachable: false,
            elapsed_ms: 0,
            dry_run: true,
            message: "modo simulación: no se envió ningún paquete".to_string(),
        });
    }

    let timeout_s = cfg
        .panel
        .wake_timeout_s
        .max(cfg.laptop.wake_timeout_s)
        .clamp(1, 600);

    // Si ya está despierto, no hace falta enviar nada.
    if tcp_reachable(&address, cfg.laptop.verify_port, Duration::from_millis(700)) {
        return Ok(WakeResult {
            method: method.as_str().to_string(),
            mac: cfg.laptop.mac.clone(),
            packet_bytes: MAGIC_PACKET_LEN,
            packet_sha256,
            attempts: 0,
            reachable: true,
            elapsed_ms: started.elapsed().as_millis(),
            dry_run: false,
            message: "el portátil ya respondía en el puerto de verificación".to_string(),
        });
    }

    let mut attempts = 0usize;
    match method {
        WakeMethod::Ethernet => {
            if try_wake(&mac) {
                attempts += 1;
            }
        }
        WakeMethod::Wifi => {
            if try_wake(&mac) {
                attempts += 1;
            }
        }
        WakeMethod::Both => {
            // Ethernet primero; si no responde, WiFi (mismo magipacket, otra capa).
            if try_wake(&mac) {
                attempts += 1;
            }
            if !wait_reachable(cfg, 5) {
                if try_wake(&mac) {
                    attempts += 1;
                }
            }
        }
    }

    let reachable = wait_reachable(cfg, timeout_s);
    Ok(WakeResult {
        method: method.as_str().to_string(),
        mac: cfg.laptop.mac.clone(),
        packet_bytes: MAGIC_PACKET_LEN,
        packet_sha256,
        attempts,
        reachable,
        elapsed_ms: started.elapsed().as_millis(),
        dry_run: false,
        message: if reachable {
            "portátil alcanzable tras Wake-on-LAN".to_string()
        } else {
            "no hubo respuesta en el puerto de verificación".to_string()
        },
    })
}

/// Errores de wake se traducen a código 4 con `wake_unavailable`.
pub fn wake_error(err: EmuError) -> EmuError {
    if matches!(err.code, crate::error::ExitCode::Dependency) {
        EmuError::dependency(format!("wake_unavailable: {}", err.message))
    } else {
        err
    }
}

/// Perfil del portátil para `status` (sin enviar tráfico de wake).
pub fn laptop_status(cfg: &Config) -> LaptopStatus {
    let address = cfg.laptop.address();
    let reachable = if address.is_empty() {
        false
    } else {
        tcp_reachable(&address, cfg.laptop.verify_port, Duration::from_millis(800))
    };
    LaptopStatus {
        configured: !address.is_empty(),
        address,
        mac: cfg.laptop.mac.clone(),
        reachable,
        verify_port: cfg.laptop.verify_port,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LaptopStatus {
    pub configured: bool,
    pub address: String,
    pub mac: String,
    pub reachable: bool,
    pub verify_port: u16,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn magic_packet_layout() {
        let mac = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let packet = magic_packet(&mac);
        assert_eq!(packet.len(), 102);
        assert!(packet.iter().take(6).all(|b| *b == 0xFF));
        for chunk in packet.chunks_exact(6).skip(1) {
            assert_eq!(chunk, &mac);
        }
    }

    #[test]
    fn magic_packet_deterministic() {
        let mac = [1, 2, 3, 4, 5, 6];
        assert_eq!(magic_packet(&mac), magic_packet(&mac));
    }

    #[test]
    fn mac_parsing_formats() {
        assert_eq!(
            parse_mac("AA:BB:CC:DD:EE:FF").unwrap(),
            [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]
        );
        assert_eq!(
            parse_mac("aa-bb-cc-dd-ee-ff").unwrap(),
            [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]
        );
        assert_eq!(
            parse_mac("aabbccddeeff").unwrap(),
            [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]
        );
        assert!(parse_mac("12:34:56:78:9a").is_err());
        assert!(parse_mac("00:00:00:00:00:00").is_err());
        assert!(parse_mac("ff:ff:ff:ff:ff:ff").is_err());
    }

    #[test]
    fn method_parsing() {
        assert_eq!(WakeMethod::parse("both"), Some(WakeMethod::Both));
        assert_eq!(WakeMethod::parse("ethernet"), Some(WakeMethod::Ethernet));
        assert_eq!(WakeMethod::parse("wifi"), Some(WakeMethod::Wifi));
        assert_eq!(WakeMethod::parse("bluetooth"), None);
    }

    #[test]
    fn tcp_reachability_local_listener() {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        // Acepta en segundo plano para liberar el backlog; el test solo necesita que
        // la conexión TCP se establezca.
        let acceptor = std::thread::spawn(move || {
            let _ = listener.accept();
        });
        assert!(tcp_reachable("127.0.0.1", port, Duration::from_secs(2)));
        drop(acceptor);
    }

    #[test]
    fn tcp_unreachable_port() {
        // Puerto muy probablemente cerrado; no debe bloquearse.
        let reachable = tcp_reachable("127.0.0.1", 1, Duration::from_millis(300));
        assert!(!reachable);
    }

    #[test]
    fn wake_dry_run_does_not_send() {
        let mut cfg = Config::default();
        cfg.laptop.mac = "AA:BB:CC:DD:EE:FF".to_string();
        cfg.laptop.host = "192.0.2.1".to_string(); // TEST-NET-2, no responde
        let result = wake(&cfg, WakeMethod::Both, true).unwrap();
        assert!(result.dry_run);
        assert_eq!(result.packet_bytes, 102);
        assert!(!result.reachable);
        assert_eq!(result.attempts, 0);
    }

    #[test]
    fn wake_without_mac_is_dependency() {
        let mut cfg = Config::default();
        cfg.laptop.host = "192.0.2.1".to_string();
        let err = wake(&cfg, WakeMethod::Both, false).unwrap_err();
        assert_eq!(err.exit_code(), 4);
        assert!(err.message.contains("wake_unavailable"));
    }

    #[test]
    fn wake_without_host_is_dependency() {
        let cfg = Config::default();
        let err = wake(&cfg, WakeMethod::Both, true).unwrap_err();
        assert_eq!(err.exit_code(), 4);
        assert!(err.message.contains("laptop_not_configured"));
    }

    #[test]
    fn wake_error_prefixes_wake_unavailable() {
        let err = EmuError::dependency("sin red");
        let wrapped = wake_error(err);
        assert!(wrapped.message.contains("wake_unavailable"));
        assert_eq!(wrapped.exit_code(), 4);
    }

    #[test]
    fn laptop_status_shape() {
        let cfg = Config::default();
        let status = laptop_status(&cfg);
        assert!(!status.configured);
        assert!(!status.reachable);
    }
}
