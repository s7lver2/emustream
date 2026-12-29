//! Parser mínimo del CLI (sin dependencias extra).
//!
//! Soporta `--root`, `--config`, `--json`, `--dry-run`, `--force`, `--yes` y las
//! opciones de cada subcomando (`--clave valor` o `--clave=valor`).

use std::path::PathBuf;

use crate::error::{EmuError, Result};
use crate::power::PowerAction;
use crate::saves::Slot;
use crate::seed_games::Source;
use crate::wake::WakeMethod;

#[derive(Debug, Clone)]
pub enum Command {
    Help,
    Status,
    GamesList,
    GamesAdd {
        name: String,
        system: String,
        source: Source,
        path: Option<PathBuf>,
        cover: Option<PathBuf>,
        enabled: bool,
    },
    GamesRemove {
        id: u32,
    },
    Launch {
        game_id: u32,
    },
    SavesList {
        game_id: u32,
    },
    SavesBackup {
        game_id: u32,
    },
    SavesCopy {
        game_id: u32,
        from: Slot,
        to: Slot,
    },
    SavesRestore {
        game_id: u32,
        from: Slot,
    },
    SavesRotate {
        game_id: u32,
    },
    AlertsList {
        since: String,
    },
    AlertsSend {
        game_id: Option<u32>,
        kind: String,
        message: String,
        logs: Option<PathBuf>,
    },
    AlertsResolve {
        id: String,
        by: String,
    },
    AlertsRetry,
    Wake {
        method: WakeMethod,
    },
    Power {
        action: PowerAction,
    },
    UpdateCheck,
    UpdateApply,
    UpdateRollback,
    PairGenerate,
    PairApprove {
        pubkey: String,
        token: String,
    },
    PairStatus,
    /// Gancho de pruebas: simula un emulador y registra la invocación.
    EmuStub,
    SelfTest,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub command: Command,
    pub json: bool,
    pub root: Option<PathBuf>,
    pub config: Option<PathBuf>,
    pub dry_run: bool,
    pub force: bool,
    pub yes: bool,
}

const COMMANDS: &[&[&str]] = &[
    &["pair", "approve"],
    &["pair", "generate"],
    &["pair", "status"],
    &["power", "shutdown"],
    &["power", "reboot"],
    &["saves", "copy"],
    &["saves", "restore"],
    &["saves", "rotate"],
    &["saves", "backup"],
    &["saves", "list"],
    &["alerts", "resolve"],
    &["alerts", "send"],
    &["alerts", "retry"],
    &["alerts", "list"],
    &["update", "rollback"],
    &["update", "apply"],
    &["update", "check"],
    &["games", "remove"],
    &["games", "add"],
    &["games", "list"],
    &["launch"],
    &["emu-stub"],
    &["status"],
    &["wake"],
    &["self-test"],
    &["help"],
];

fn usage(message: impl Into<String>) -> EmuError {
    EmuError::usage(message)
}

fn opt_str(opts: &[(String, Option<String>)], key: &str) -> Option<String> {
    opts.iter()
        .rev()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.clone())
}

fn opt_u32(opts: &[(String, Option<String>)], key: &str) -> Result<Option<u32>> {
    match opt_str(opts, key) {
        Some(v) => v
            .parse::<u32>()
            .map(Some)
            .map_err(|_| usage(format!("{key} espera un número entero positivo: '{v}'"))),
        None => Ok(None),
    }
}

fn opt_required_u32(opts: &[(String, Option<String>)], key: &str) -> Result<u32> {
    opt_u32(opts, key)?.ok_or_else(|| usage(format!("{key} es obligatorio")))
}

fn opt_path(opts: &[(String, Option<String>)], key: &str) -> Result<Option<PathBuf>> {
    Ok(opt_str(opts, key).map(PathBuf::from))
}

fn is_flag(key: &str) -> bool {
    matches!(
        key,
        "--force" | "--yes" | "--dry-run" | "--json" | "--help" | "--enabled" | "--disabled"
    )
}

pub fn parse(args: &[String]) -> Result<Options> {
    let mut positionals: Vec<String> = Vec::new();
    let mut opts: Vec<(String, Option<String>)> = Vec::new();
    let mut json = true;
    let mut root: Option<PathBuf> = None;
    let mut config: Option<PathBuf> = None;
    let mut dry_run = false;
    let mut force = false;
    let mut yes = false;

    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--" {
            positionals.extend(args[i + 1..].iter().cloned());
            break;
        }
        if let Some(rest) = arg.strip_prefix("--root=") {
            root = Some(PathBuf::from(rest));
            i += 1;
            continue;
        }
        if let Some(rest) = arg.strip_prefix("--config=") {
            config = Some(PathBuf::from(rest));
            i += 1;
            continue;
        }
        match arg {
            "--json" => json = true,
            "--no-json" => {
                return Err(usage(
                    "--no-json: este CLI emite siempre JSON en stdout; quita esa opción",
                ))
            }
            "--dry-run" => dry_run = true,
            "--force" => force = true,
            "--yes" => yes = true,
            "-h" | "--help" => {
                return Ok(Options {
                    command: Command::Help,
                    json,
                    root,
                    config,
                    dry_run,
                    force,
                    yes,
                })
            }
            "--root" | "--config" => {
                let key = arg;
                i += 1;
                let value = args
                    .get(i)
                    .ok_or_else(|| usage(format!("{key} requiere un valor")))?;
                if key == "--root" {
                    root = Some(PathBuf::from(value));
                } else {
                    config = Some(PathBuf::from(value));
                }
            }
            _ if arg.starts_with('-') && arg.len() > 1 => {
                let (key, inline) = match arg.split_once('=') {
                    Some((k, v)) => (k.to_string(), Some(v.to_string())),
                    None => (arg.to_string(), None),
                };
                if is_flag(&key) {
                    opts.push((key, None));
                } else {
                    let value = match inline {
                        Some(v) => v,
                        None => {
                            i += 1;
                            args.get(i)
                                .cloned()
                                .ok_or_else(|| usage(format!("{key} requiere un valor")))?
                        }
                    };
                    opts.push((key, Some(value)));
                }
            }
            _ => positionals.push(arg.to_string()),
        }
        i += 1;
    }

    // Comando: prefijo más largo que coincida (2 palabras antes que 1).
    let mut matched: usize = 0;
    for candidate in COMMANDS {
        if positionals.len() >= candidate.len()
            && positionals[..candidate.len()]
                .iter()
                .zip(candidate.iter())
                .all(|(a, b)| a == b)
        {
            matched = candidate.len();
            break;
        }
    }
    if matched == 0 {
        let known: Vec<String> = COMMANDS.iter().map(|c| c.join(" ")).collect();
        return Err(usage(format!(
            "comando desconocido '{}'. Comandos: {}",
            positionals.join(" "),
            known.join(", ")
        )));
    }
    let extra = &positionals[matched..];
    if !extra.is_empty() {
        return Err(usage(format!(
            "argumentos inesperados: {}",
            extra.join(" ")
        )));
    }

    let head: Vec<&str> = positionals[..matched].iter().map(|s| s.as_str()).collect();
    let command = match head.as_slice() {
        ["status"] => Command::Status,
        ["help"] => Command::Help,
        ["self-test"] => Command::SelfTest,
        ["launch"] => Command::Launch {
            game_id: opt_required_u32(&opts, "--game")?,
        },
        ["games", "list"] => Command::GamesList,
        ["games", "add"] => Command::GamesAdd {
            name: opt_required_str(&opts, "--name")?,
            system: opt_required_str(&opts, "--system")?,
            source: match opt_str(&opts, "--source").as_deref().unwrap_or("console") {
                "console" | "consola" | "raspberry" | "pi" => Source::Console,
                "laptop" | "portátil" | "portatil" | "pc" => Source::Laptop,
                other => {
                    return Err(usage(format!(
                        "--source inválido '{other}' (console o laptop)"
                    )))
                }
            },
            path: opt_path(&opts, "--path")?,
            cover: opt_path(&opts, "--cover")?,
            enabled: !opts.iter().any(|(k, _)| k == "--disabled"),
        },
        ["games", "remove"] => Command::GamesRemove {
            id: opt_required_u32(&opts, "--id")?,
        },
        ["saves", "list"] => Command::SavesList {
            game_id: opt_required_u32(&opts, "--game")?,
        },
        ["saves", "backup"] => Command::SavesBackup {
            game_id: opt_required_u32(&opts, "--game")?,
        },
        ["saves", "copy"] => Command::SavesCopy {
            game_id: opt_required_u32(&opts, "--game")?,
            from: parse_slot(&opts, "--from")?,
            to: parse_slot(&opts, "--to")?,
        },
        ["saves", "restore"] => Command::SavesRestore {
            game_id: opt_required_u32(&opts, "--game")?,
            from: parse_slot(&opts, "--from")?,
        },
        ["saves", "rotate"] => Command::SavesRotate {
            game_id: opt_required_u32(&opts, "--game")?,
        },
        ["alerts", "list"] => Command::AlertsList {
            since: opt_str(&opts, "--since").unwrap_or_else(|| "0".to_string()),
        },
        ["alerts", "send"] => Command::AlertsSend {
            game_id: opt_u32(&opts, "--game")?,
            kind: opt_required_str(&opts, "--kind")?,
            message: opt_required_str(&opts, "--message")?,
            logs: opt_path(&opts, "--logs")?,
        },
        ["alerts", "resolve"] => Command::AlertsResolve {
            id: opt_required_str(&opts, "--id")?,
            by: opt_str(&opts, "--by").unwrap_or_else(|| "local".to_string()),
        },
        ["alerts", "retry"] => Command::AlertsRetry,
        ["wake"] => Command::Wake {
            method: match opt_str(&opts, "--method").as_deref().unwrap_or("both") {
                "both" | "ambos" => WakeMethod::Both,
                "ethernet" | "eth" | "cable" => WakeMethod::Ethernet,
                "wifi" | "wireless" | "wlan" => WakeMethod::Wifi,
                other => {
                    return Err(usage(format!(
                        "--method inválido '{other}' (both|ethernet|wifi)"
                    )))
                }
            },
        },
        ["power", "shutdown"] | ["power", "reboot"] => Command::Power {
            action: if head[1] == "reboot" {
                PowerAction::Reboot
            } else {
                PowerAction::Shutdown
            },
        },
        ["update", "check"] => Command::UpdateCheck,
        ["update", "apply"] => Command::UpdateApply,
        ["update", "rollback"] => Command::UpdateRollback,
        ["pair", "generate"] => Command::PairGenerate,
        ["pair", "approve"] => Command::PairApprove {
            pubkey: opt_required_str(&opts, "--pubkey")?,
            token: opt_required_str(&opts, "--token")?,
        },
        ["pair", "status"] => Command::PairStatus,
        ["emu-stub"] => Command::EmuStub,
        _ => unreachable!("el prefijo ya fue validado"),
    };

    Ok(Options {
        command,
        json,
        root,
        config,
        dry_run,
        force,
        yes,
    })
}

fn opt_required_str(opts: &[(String, Option<String>)], key: &str) -> Result<String> {
    opt_str(opts, key).ok_or_else(|| usage(format!("{key} es obligatorio")))
}

fn parse_slot(opts: &[(String, Option<String>)], key: &str) -> Result<Slot> {
    let value = opt_str(opts, key).ok_or_else(|| usage(format!("{key} es obligatorio")))?;
    Slot::parse(&value)
        .ok_or_else(|| usage(format!("{key} inválido '{value}' (current|prev-1|prev-2)")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_status() {
        let opts = parse(&args(&["status"])).unwrap();
        assert!(matches!(opts.command, Command::Status));
        assert!(opts.json);
    }

    #[test]
    fn parses_nested_command_and_options() {
        let opts = parse(&args(&[
            "games",
            "add",
            "--name",
            "Nuevo",
            "--system",
            "NES",
            "--source",
            "laptop",
            "--path",
            "/games/x.nes",
            "--json",
        ]))
        .unwrap();
        match opts.command {
            Command::GamesAdd {
                name,
                system,
                source,
                path,
                ..
            } => {
                assert_eq!(name, "Nuevo");
                assert_eq!(system, "NES");
                assert!(matches!(source, Source::Laptop));
                assert_eq!(path.unwrap(), PathBuf::from("/games/x.nes"));
            }
            _ => panic!("no es games add"),
        }
    }

    #[test]
    fn parses_equals_and_root() {
        let opts = parse(&args(&[
            "--root=/tmp/x",
            "saves",
            "copy",
            "--game=3",
            "--from=current",
            "--to=prev-1",
        ]))
        .unwrap();
        assert_eq!(opts.root.unwrap(), PathBuf::from("/tmp/x"));
        match opts.command {
            Command::SavesCopy { game_id, from, to } => {
                assert_eq!(game_id, 3);
                assert_eq!(from.as_str(), "current");
                assert_eq!(to.as_str(), "prev-1");
            }
            _ => panic!("no es saves copy"),
        }
    }

    #[test]
    fn parses_power_action() {
        let opts = parse(&args(&["power", "reboot", "--dry-run"])).unwrap();
        assert!(matches!(
            opts.command,
            Command::Power {
                action: PowerAction::Reboot
            }
        ));
        assert!(opts.dry_run);
    }

    #[test]
    fn parses_pair_approve() {
        let opts = parse(&args(&[
            "pair", "approve", "--pubkey", "aa", "--token", "12345678",
        ]))
        .unwrap();
        match opts.command {
            Command::PairApprove { pubkey, token } => {
                assert_eq!(pubkey, "aa");
                assert_eq!(token, "12345678");
            }
            _ => panic!("no es pair approve"),
        }
    }

    #[test]
    fn unknown_command_is_usage() {
        let err = parse(&args(&["correr"])).unwrap_err();
        assert_eq!(err.exit_code(), 2);
    }

    #[test]
    fn missing_required_is_usage() {
        assert!(parse(&args(&["launch"])).is_err());
        assert!(parse(&args(&["games", "add", "--name", "x"])).is_err());
        assert!(parse(&args(&["alerts", "send", "--kind", "k"])).is_err());
    }

    #[test]
    fn unexpected_positional_is_usage() {
        assert!(parse(&args(&["status", "extra"])).is_err());
    }

    #[test]
    fn no_json_is_rejected() {
        assert_eq!(
            parse(&args(&["--no-json", "status"]))
                .unwrap_err()
                .exit_code(),
            2
        );
    }

    #[test]
    fn help_is_recognized() {
        assert!(matches!(
            parse(&args(&["--help"])).unwrap().command,
            Command::Help
        ));
    }

    #[test]
    fn emu_stub_hidden_command() {
        assert!(matches!(
            parse(&args(&["emu-stub"])).unwrap().command,
            Command::EmuStub
        ));
    }
}
