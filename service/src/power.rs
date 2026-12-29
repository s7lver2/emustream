//! Apagado/reinicio protegido.
//!
//! Requiere emparejamiento (lo aplica `main`) y, por defecto, no apaga con una
//! partida activa salvo `--force` (o `power.allow_running_game`). En modo
//! `--dry-run` no ejecuta nada: devuelve el plan exacto. El programa y argumentos
//! son configurables (`power.program`) para pruebas y para entornos sin systemd.

use std::time::Duration;

use serde::Serialize;

use crate::config::Config;
use crate::error::{EmuError, Result};
use crate::sanitize::sanitize_text;
use crate::util::{run_command, CommandSpec};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Shutdown,
    Reboot,
}

impl PowerAction {
    pub fn as_str(self) -> &'static str {
        match self {
            PowerAction::Shutdown => "shutdown",
            PowerAction::Reboot => "reboot",
        }
    }

    pub fn parse(value: &str) -> Option<PowerAction> {
        match value.trim().to_ascii_lowercase().as_str() {
            "shutdown" | "poweroff" | "off" => Some(PowerAction::Shutdown),
            "reboot" | "restart" => Some(PowerAction::Reboot),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PowerPlan {
    pub action: String,
    pub program: String,
    pub args: Vec<String>,
    pub dry_run: bool,
    pub running_game: Option<u32>,
    pub force: bool,
    pub guard: Vec<String>,
    pub message: String,
}

pub fn plan(
    cfg: &Config,
    action: PowerAction,
    force: bool,
    dry_run: bool,
    running_game: Option<u32>,
) -> Result<PowerPlan> {
    let mut guard = Vec::new();

    if let Some(game_id) = running_game {
        if !force && !cfg.power.allow_running_game {
            return Err(EmuError::conflict(format!(
                "hay una partida activa (juego {game_id}); cierra el emulador o usa --force"
            ))
            .with_error_code("game_running"));
        }
        if force && !cfg.power.allow_running_game {
            guard.push("--force permite operar con una partida activa".to_string());
        }
    }

    if cfg.power.program.trim().is_empty() {
        return Err(EmuError::dependency(
            "power_program_missing: configura power.program",
        ));
    }

    let (args, what) = match action {
        PowerAction::Shutdown => (&cfg.power.shutdown_args, "apagado"),
        PowerAction::Reboot => (&cfg.power.reboot_args, "reiniciado"),
    };

    let mut message = format!(
        "se va a ejecutar {} {} {}",
        cfg.power.program,
        args.join(" "),
        what
    );
    if dry_run {
        message.push_str(" (modo simulación: no se ejecuta)");
    }
    if !guard.is_empty() {
        message.push_str(&format!("; {}", guard.join("; ")));
    }

    Ok(PowerPlan {
        action: action.as_str().to_string(),
        program: cfg.power.program.clone(),
        args: args.clone(),
        dry_run,
        running_game,
        force,
        guard,
        message,
    })
}

pub fn execute(plan: &PowerPlan) -> Result<()> {
    if plan.dry_run {
        return Ok(());
    }
    let output = run_command(&CommandSpec {
        program: plan.program.clone(),
        args: plan.args.clone(),
        timeout: Duration::from_secs(60),
        ..Default::default()
    })
    .map_err(|e| EmuError::dependency(format!("power_command_failed: {e}")))?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(EmuError::dependency(format!(
            "power_command_failed: salió {:?} con {}",
            output.status.code(),
            sanitize_text(&stderr).text
        ))
        .with_error_code("power_command_failed"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn cfg() -> Config {
        let mut cfg = Config::default();
        cfg.power.program = "systemctl".to_string();
        cfg
    }

    #[test]
    fn shutdown_plan_shape() {
        let plan = plan(&cfg(), PowerAction::Shutdown, false, true, None).unwrap();
        assert_eq!(plan.action, "shutdown");
        assert_eq!(plan.program, "systemctl");
        assert_eq!(plan.args, vec!["poweroff"]);
        assert!(plan.dry_run);
        assert!(plan.message.contains("simulación"));
    }

    #[test]
    fn reboot_args() {
        let plan = plan(&cfg(), PowerAction::Reboot, false, false, None).unwrap();
        assert_eq!(plan.action, "reboot");
        assert_eq!(plan.args, vec!["reboot"]);
        assert!(!plan.dry_run);
    }

    #[test]
    fn running_game_needs_force() {
        let err = plan(&cfg(), PowerAction::Shutdown, false, false, Some(7)).unwrap_err();
        assert_eq!(err.exit_code(), 5);
        assert_eq!(err.error_code, "game_running");
        assert!(err.message.contains("juego 7"));

        let plan = plan(&cfg(), PowerAction::Shutdown, true, false, Some(7)).unwrap();
        assert!(plan.force);
        assert!(plan.guard.iter().any(|g| g.contains("--force")));
    }

    #[test]
    fn allow_running_game_config() {
        let mut cfg = cfg();
        cfg.power.allow_running_game = true;
        let plan = plan(&cfg, PowerAction::Reboot, false, false, Some(3)).unwrap();
        assert!(plan.running_game == Some(3));
        assert!(plan.guard.is_empty());
    }

    #[test]
    fn missing_program_is_dependency() {
        let mut cfg = cfg();
        cfg.power.program = "   ".to_string();
        let err = plan(&cfg, PowerAction::Shutdown, false, false, None).unwrap_err();
        assert_eq!(err.exit_code(), 4);
    }

    #[test]
    fn dry_run_executes_nothing() {
        let mut cfg = cfg();
        cfg.power.program = "este-programa-no-existe-xyz".to_string();
        let plan = plan(&cfg, PowerAction::Shutdown, false, true, None).unwrap();
        assert!(execute(&plan).is_ok());
    }

    #[test]
    fn execute_failure_is_dependency() {
        let mut cfg = cfg();
        cfg.power.program = "este-programa-no-existe-xyz".to_string();
        let plan = plan(&cfg, PowerAction::Shutdown, false, false, None).unwrap();
        let err = execute(&plan).unwrap_err();
        assert_eq!(err.exit_code(), 4);
        assert!(err.message.contains("power_command_failed"));
    }

    #[test]
    fn action_parsing() {
        assert_eq!(PowerAction::parse("shutdown"), Some(PowerAction::Shutdown));
        assert_eq!(PowerAction::parse("reboot"), Some(PowerAction::Reboot));
        assert_eq!(PowerAction::parse("suspend"), None);
    }
}
