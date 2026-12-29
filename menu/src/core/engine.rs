//! Máquina de estados del menú y su conexión con `emustreamctl`.
//!
//! Reglas de navegación:
//! - izquierda/derecha: cambian de juego dentro de la fila;
//! - arriba/abajo: saltan de fila (6 columnas);
//! - Q/E: pestaña anterior/siguiente, conservando el juego seleccionado;
//! - A: lanzar/aceptar, B: volver, X: mando nuevo, Y: ayuda, MENÚ: menú anidado;
//! - en mando genérico, abajo acepta y derecha vuelve en diálogos.

use std::path::PathBuf;

use crate::core::game::{Library, Tab};
use crate::core::input::{Input, InputMap};
use crate::core::sanitize::sanitize_logs;
use crate::core::state::{ErrorKind, Screen};
use crate::emulator::{iso_now, AlertDraft, Backend, DemoMode, QueuedAlert, SaveInfo};

const WAKE_SECONDS: f32 = 6.0;
const TRANSITION_SECONDS: f32 = 0.22;
const LOW_BATTERY: u8 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerSource {
    Battery,
    Ac,
    Unknown,
}

impl PowerSource {
    pub fn label(self) -> &'static str {
        match self {
            PowerSource::Battery => "Batería",
            PowerSource::Ac => "Cargador",
            PowerSource::Unknown => "Alimentación",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerInfo {
    pub source: PowerSource,
    pub battery_pct: Option<u8>,
    pub charging: bool,
}

impl PowerInfo {
    pub fn ac() -> Self {
        Self {
            source: PowerSource::Ac,
            battery_pct: None,
            charging: false,
        }
    }

    pub fn battery(pct: u8, charging: bool) -> Self {
        Self {
            source: PowerSource::Battery,
            battery_pct: Some(pct),
            charging,
        }
    }
}

struct Transition {
    from: Screen,
    elapsed: f32,
    duration: f32,
}

impl Transition {
    fn new(from: Screen) -> Self {
        Self {
            from,
            elapsed: 0.0,
            duration: TRANSITION_SECONDS,
        }
    }

    fn alpha(&self) -> f32 {
        ((self.duration - self.elapsed) / self.duration).clamp(0.0, 1.0)
    }
}

/// Error de negocio con mensaje listo para mostrar (no técnico).
fn friendly_message(kind: ErrorKind, fallback: &str) -> String {
    let trimmed = fallback.trim();
    if trimmed.is_empty() {
        return kind.advice().to_string();
    }
    // Si el servicio devolvió un mensaje ya en español, se usa; si parece
    // una técnica (ruido de CLI), se sustituye por el consejo.
    if trimmed.contains("binary") || trimmed.contains("No such file") || trimmed.contains("error:")
    {
        kind.advice().to_string()
    } else {
        trimmed.to_string()
    }
}

fn kind_code(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::LaptopUnreachable => "laptop_unreachable",
        ErrorKind::NotPaired => "not_paired",
        ErrorKind::PermissionDenied => "permission_denied",
        ErrorKind::SaveConflict => "save_conflict",
        ErrorKind::EmulatorUnavailable => "emulator_unavailable",
        ErrorKind::CtlUnavailable => "ctl_unavailable",
        ErrorKind::Generic => "generic",
    }
}

pub struct AppCore {
    pub library: Library,
    pub screen: Screen,
    pub power: PowerInfo,
    pub backend: Backend,
    pub queue_dir: PathBuf,
    pub queued: Vec<QueuedAlert>,
    pub saves: Option<SaveInfo>,
    transition: Option<Transition>,
    pub power_off: bool,
    pub running: bool,
    pub log: Vec<String>,
}

impl AppCore {
    pub fn new(library: Library, backend: Backend, queue_dir: PathBuf) -> Self {
        Self {
            library,
            screen: Screen::Home {
                tab: Tab::All,
                selected: 0,
            },
            power: PowerInfo::ac(),
            backend,
            queue_dir,
            queued: Vec::new(),
            saves: None,
            transition: None,
            power_off: false,
            running: true,
            log: Vec::new(),
        }
    }

    pub fn with_demo(mode: DemoMode, queue_dir: PathBuf) -> Self {
        Self::new(
            Library::embedded().expect("biblioteca embebida"),
            Backend::demo(mode),
            queue_dir,
        )
    }

    pub fn with_real(ctl: PathBuf, queue_dir: PathBuf) -> Result<Self, String> {
        let library = Library::embedded()?;
        Ok(Self::new(library, Backend::real(ctl), queue_dir))
    }

    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    pub fn transition_active(&self) -> bool {
        self.transition.is_some()
    }

    pub fn transition_alpha(&self) -> f32 {
        self.transition.as_ref().map(|t| t.alpha()).unwrap_or(0.0)
    }

    pub fn is_low_battery(&self, power: &PowerInfo) -> bool {
        power.source == PowerSource::Battery
            && !power.charging
            && power.battery_pct.map_or(true, |pct| pct <= LOW_BATTERY)
    }

    pub fn demo_calls(&self) -> Option<&Vec<String>> {
        self.backend.demo_calls()
    }

    pub fn queued_count(&self) -> usize {
        self.queued.len()
    }

    pub fn clock(&self) -> String {
        iso_now()[11..16].to_string()
    }

    pub fn set_power(&mut self, power: PowerInfo) {
        let low = self.is_low_battery(&power);
        let was_paused = matches!(self.screen, Screen::Pause { .. });
        self.power = power;

        if low && !was_paused {
            let resume = std::mem::replace(&mut self.screen, Screen::Help);
            self.set_screen(Screen::Pause {
                resume: Box::new(resume),
                battery_pct: power.battery_pct.unwrap_or(0),
            });
        } else if was_paused && !low {
            if let Screen::Pause { resume, .. } = &self.screen {
                let resume = (**resume).clone();
                self.set_screen(resume);
            }
        }
    }

    /// Para exportación y pruebas: cambia de pantalla sin transición.
    pub fn debug_set_screen(&mut self, screen: Screen) {
        self.screen = screen;
        self.transition = None;
    }

    fn set_screen(&mut self, new: Screen) {
        if new == self.screen {
            return;
        }
        let old = std::mem::replace(&mut self.screen, new);
        self.transition = Some(Transition::new(old));
        let label = format!("{:?}", self.screen);
        self.log.push(format!("screen -> {label}"));
        if self.log.len() > 200 {
            self.log.drain(0..self.log.len() - 200);
        }
    }

    fn jump(&self, tab: Tab, selected: usize, delta: isize) -> usize {
        let len = self.library.indices(tab).len();
        if len <= 1 {
            return 0;
        }
        let rows = (len + 5) / 6;
        let col = selected % 6;
        let row = selected / 6;
        let new_row = (row as isize + delta).clamp(0, rows as isize - 1) as usize;
        (new_row * 6 + col).min(len - 1)
    }

    fn home_selected_id(&self) -> Option<u32> {
        let Screen::Home { tab, selected } = &self.screen else {
            return None;
        };
        let idxs = self.library.indices(*tab);
        idxs.get(*selected)
            .and_then(|&i| self.library.games().get(i))
            .map(|game| game.id)
    }

    fn change_tab(&mut self, tab: Tab, forward: bool) {
        let current = self.home_selected_id();
        let new_tab = if forward { tab.next() } else { tab.prev() };
        let idxs = self.library.indices(new_tab);
        let selected = current
            .and_then(|id| idxs.iter().position(|&i| self.library.games()[i].id == id))
            .unwrap_or(0)
            .min(idxs.len().saturating_sub(1));
        self.set_screen(Screen::Home {
            tab: new_tab,
            selected,
        });
    }

    fn refresh_saves(&mut self, game_id: u32) {
        match self.backend.saves_list(game_id) {
            Ok(info) => {
                self.saves = Some(info);
                self.log.push("saves: actualizados".to_string());
            }
            Err(err) => {
                self.saves = None;
                self.log
                    .push(format!("saves: no disponible ({})", err.code));
            }
        }
    }

    fn launch(&mut self, id: u32) {
        let Some(game) = self.library.get(id).cloned() else {
            return;
        };
        self.saves = None;
        match self.backend.launch(id, game.is_laptop()) {
            Ok(_) => {
                self.refresh_saves(id);
                if game.is_laptop() {
                    self.set_screen(Screen::Wake {
                        game_id: id,
                        progress: 0.0,
                        step: 1,
                        cancelled: false,
                    });
                } else {
                    self.set_screen(Screen::Play { game_id: id });
                }
            }
            Err(err) => {
                let kind = ErrorKind::from_code(&err.code);
                let message = friendly_message(kind, &err.message);
                match kind {
                    ErrorKind::LaptopUnreachable => self.set_screen(Screen::NoLaptop {
                        game_id: id,
                        tried: false,
                        help_sent: false,
                        queued: false,
                    }),
                    _ => self.set_screen(Screen::Error {
                        game_id: id,
                        kind,
                        message,
                        sent: false,
                        queued: false,
                    }),
                }
            }
        }
    }

    fn retry_laptop(&mut self) {
        let id = match self.screen {
            Screen::NoLaptop { game_id, .. } => game_id,
            _ => return,
        };
        let Some(game) = self.library.get(id).cloned() else {
            return;
        };
        match self.backend.launch(id, game.is_laptop()) {
            Ok(_) => {
                self.refresh_saves(id);
                self.set_screen(Screen::Wake {
                    game_id: id,
                    progress: 0.0,
                    step: 1,
                    cancelled: false,
                });
            }
            Err(err) => {
                if ErrorKind::from_code(&err.code) == ErrorKind::LaptopUnreachable {
                    if let Screen::NoLaptop { tried, .. } = &mut self.screen {
                        *tried = true;
                    }
                    self.log
                        .push("wake: el portátil sigue sin responder".to_string());
                } else {
                    let kind = ErrorKind::from_code(&err.code);
                    let message = friendly_message(kind, &err.message);
                    self.set_screen(Screen::Error {
                        game_id: id,
                        kind,
                        message,
                        sent: false,
                        queued: false,
                    });
                }
            }
        }
    }

    fn alert_logs(&self, game_id: u32, kind: ErrorKind) -> String {
        let game = self.library.get(game_id);
        let mut logs = String::new();
        logs.push_str("menú emustream v1; acción: enviar aviso; ");
        logs.push_str(&format!(
            "juego: {} ({})",
            game.map(|g| g.name.as_str()).unwrap_or("-"),
            game_id
        ));
        logs.push_str(&format!(
            "; error: {}; hora: {}\n",
            kind_code(kind),
            iso_now()
        ));
        logs.push_str(
            "contexto: selección de juego y acción de la usuaria; sin contraseñas ni claves.\n",
        );
        logs.push_str("señal: menú local; cola local si el PC no responde.\n");
        let (clean, _n) = sanitize_logs(&logs);
        clean
    }

    fn mark_alert(&mut self, sent: bool, queued: bool, help: bool) {
        match &mut self.screen {
            Screen::Error {
                sent: s, queued: q, ..
            } => {
                *s = sent;
                *q = queued;
            }
            Screen::NoLaptop {
                help_sent: h,
                queued: q,
                ..
            } => {
                *h = help;
                *q = queued;
            }
            _ => {}
        }
    }

    fn send_alert(&mut self, id: u32, kind: ErrorKind, message: String, help: bool) {
        let logs = self.alert_logs(id, kind);
        let draft = AlertDraft::new(
            id,
            self.library
                .get(id)
                .map(|game| game.name.clone())
                .unwrap_or_default(),
            kind_code(kind),
            message,
            logs,
        );
        match self.backend.send_alert(&draft) {
            Ok(_) => {
                self.mark_alert(true, false, help);
                self.log.push("aviso: enviado al PC".to_string());
            }
            Err(err) => {
                let alert = QueuedAlert::from(&draft);
                match self.enqueue_alert(alert) {
                    Ok(()) => {
                        self.mark_alert(false, true, help);
                        self.log.push("aviso: guardado en cola local".to_string());
                    }
                    Err(queue_err) => {
                        self.mark_alert(false, false, help);
                        self.log
                            .push(format!("aviso: cola local falló ({queue_err})"));
                        if let Screen::Error { message, .. } = &mut self.screen {
                            message.push_str(" Tampoco se pudo guardar la cola.");
                        }
                    }
                }
                let _ = err;
            }
        }
    }

    fn enqueue_alert(&mut self, alert: QueuedAlert) -> Result<(), String> {
        std::fs::create_dir_all(&self.queue_dir)
            .map_err(|e| format!("no pude crear la cola: {e}"))?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| format!("{:x}", d.as_nanos()))
            .unwrap_or_else(|_| "0".to_string());
        let path = self.queue_dir.join(format!("alert-{stamp}.json"));
        let bytes = serde_json::to_vec_pretty(&alert)
            .map_err(|e| format!("no pude serializar el aviso: {e}"))?;
        std::fs::write(&path, bytes)
            .map_err(|e| format!("no pude escribir {}: {e}", path.display()))?;
        self.queued.push(alert);
        Ok(())
    }

    pub fn handle(&mut self, input: Input, map: InputMap) {
        if !self.running || self.power_off {
            return;
        }

        match &mut self.screen {
            Screen::Home { tab, selected } => match input {
                Input::Left => {
                    *selected = selected.saturating_sub(1);
                }
                Input::Right => {
                    let len = self.library.indices(*tab).len();
                    if *selected + 1 < len {
                        *selected += 1;
                    }
                }
                Input::Up => {
                    let tab = *tab;
                    let current = *selected;
                    let len = self.library.indices(tab).len();
                    *selected = if len <= 1 {
                        0
                    } else {
                        let rows = (len + 5) / 6;
                        let col = current % 6;
                        let row = current / 6;
                        let new_row = (row as isize - 1).clamp(0, rows as isize - 1) as usize;
                        (new_row * 6 + col).min(len - 1)
                    };
                }
                Input::Down => {
                    let tab = *tab;
                    let current = *selected;
                    let len = self.library.indices(tab).len();
                    *selected = if len <= 1 {
                        0
                    } else {
                        let rows = (len + 5) / 6;
                        let col = current % 6;
                        let row = current / 6;
                        let new_row = (row as isize + 1).clamp(0, rows as isize - 1) as usize;
                        (new_row * 6 + col).min(len - 1)
                    };
                }
                Input::A => {
                    if let Some(id) = self.home_selected_id() {
                        self.launch(id);
                    }
                }
                Input::Q => {
                    let tab = *tab;
                    self.change_tab(tab, false);
                }
                Input::E => {
                    let tab = *tab;
                    self.change_tab(tab, true);
                }
                Input::X => self.set_screen(Screen::Pair { step: 0 }),
                Input::Y => self.set_screen(Screen::Help),
                Input::Menu => self.set_screen(Screen::Menu { selected: 0 }),
                Input::B | Input::Pause | Input::Start | Input::Select => {}
                _ => {}
            },

            Screen::Pair { step } => match input {
                Input::A => {
                    if *step >= 2 {
                        self.set_screen(Screen::Home {
                            tab: Tab::All,
                            selected: 0,
                        });
                    } else {
                        *step += 1;
                    }
                }
                Input::Down if map.is_generic() => {
                    if *step >= 2 {
                        self.set_screen(Screen::Home {
                            tab: Tab::All,
                            selected: 0,
                        });
                    } else {
                        *step += 1;
                    }
                }
                Input::B => {
                    self.set_screen(Screen::Home {
                        tab: Tab::All,
                        selected: 0,
                    });
                }
                Input::Right if map.is_generic() => {
                    self.set_screen(Screen::Home {
                        tab: Tab::All,
                        selected: 0,
                    });
                }
                _ => {}
            },

            Screen::Wake { cancelled, .. } => match input {
                Input::B => {
                    self.set_screen(Screen::Home {
                        tab: Tab::All,
                        selected: 0,
                    });
                }
                Input::Menu => self.set_screen(Screen::Menu { selected: 0 }),
                _ => {
                    if *cancelled {
                        self.set_screen(Screen::Home {
                            tab: Tab::All,
                            selected: 0,
                        });
                    }
                }
            },

            Screen::Play { .. } => match input {
                Input::B => {
                    self.set_screen(Screen::Home {
                        tab: Tab::All,
                        selected: 0,
                    });
                }
                Input::Y => self.set_screen(Screen::Help),
                Input::X => self.set_screen(Screen::Pair { step: 0 }),
                Input::Menu => self.set_screen(Screen::Menu { selected: 0 }),
                _ => {}
            },

            Screen::Error { .. } => match input {
                Input::B => {
                    self.set_screen(Screen::Home {
                        tab: Tab::All,
                        selected: 0,
                    });
                }
                Input::A => {
                    if let Screen::Error {
                        game_id,
                        kind,
                        message,
                        sent,
                        queued,
                    } = &self.screen
                    {
                        if !*sent && !*queued {
                            let id = *game_id;
                            let kind = *kind;
                            let message = message.clone();
                            self.send_alert(id, kind, message, false);
                        }
                    }
                }
                Input::Menu => self.set_screen(Screen::Menu { selected: 0 }),
                _ => {}
            },

            Screen::NoLaptop { game_id, .. } => match input {
                Input::A => self.retry_laptop(),
                Input::Y => {
                    let id = *game_id;
                    let kind = ErrorKind::LaptopUnreachable;
                    let message =
                        "El portátil no respondió al intentar abrir el juego.".to_string();
                    self.send_alert(id, kind, message, true);
                }
                Input::B => {
                    self.set_screen(Screen::Home {
                        tab: Tab::All,
                        selected: 0,
                    });
                }
                Input::Menu => self.set_screen(Screen::Menu { selected: 0 }),
                _ => {}
            },

            Screen::Help | Screen::Control => match input {
                Input::B => {
                    self.set_screen(Screen::Home {
                        tab: Tab::All,
                        selected: 0,
                    });
                }
                Input::Menu => self.set_screen(Screen::Menu { selected: 0 }),
                _ => {}
            },

            Screen::Menu { selected } => match input {
                Input::Up | Input::Left => {
                    *selected = selected.saturating_sub(1);
                }
                Input::Down | Input::Right => {
                    if *selected + 1 < 4 {
                        *selected += 1;
                    }
                }
                Input::A => match *selected {
                    0 => {
                        self.set_screen(Screen::ShutdownConfirm {
                            confirmed: false,
                            message: String::new(),
                        });
                    }
                    1 => self.set_screen(Screen::Help),
                    2 => self.set_screen(Screen::Control),
                    _ => {
                        self.set_screen(Screen::Home {
                            tab: Tab::All,
                            selected: 0,
                        });
                    }
                },
                Input::B | Input::Menu => {
                    self.set_screen(Screen::Home {
                        tab: Tab::All,
                        selected: 0,
                    });
                }
                _ => {}
            },

            Screen::ShutdownConfirm { confirmed, .. } => match input {
                Input::A if !*confirmed => match self.backend.power_shutdown() {
                    Ok(_) => {
                        self.power_off = true;
                        self.running = false;
                        self.set_screen(Screen::ShutdownConfirm {
                            confirmed: true,
                            message: "Apagando...".to_string(),
                        });
                    }
                    Err(err) => {
                        self.set_screen(Screen::ShutdownConfirm {
                            confirmed: false,
                            message: format!("No se pudo apagar: {}", err.message),
                        });
                    }
                },
                Input::B | Input::Menu => {
                    self.set_screen(Screen::Menu { selected: 0 });
                }
                _ => {}
            },

            Screen::Pause { resume, .. } => match input {
                Input::B | Input::A => {
                    let resume = (**resume).clone();
                    self.set_screen(resume);
                }
                Input::Menu => self.set_screen(Screen::Menu { selected: 0 }),
                _ => {}
            },
        }
    }

    pub fn tick(&mut self, dt: f32) {
        if !self.running || dt <= 0.0 {
            return;
        }

        if let Some(transition) = self.transition.as_mut() {
            transition.elapsed += dt;
            if transition.elapsed >= transition.duration {
                self.transition = None;
            }
        }

        if matches!(self.screen, Screen::Pause { .. }) && !self.is_low_battery(&self.power) {
            if let Screen::Pause { resume, .. } = &self.screen {
                let resume = (**resume).clone();
                self.set_screen(resume);
            }
            return;
        }

        let mut next: Option<Screen> = None;
        if let Screen::Wake {
            game_id,
            progress,
            step,
            cancelled,
            ..
        } = &mut self.screen
        {
            if !*cancelled {
                *progress = (*progress + dt / WAKE_SECONDS).min(1.0);
                *step = if *progress < 0.35 {
                    1
                } else if *progress < 0.98 {
                    2
                } else {
                    3
                };
                if *progress >= 1.0 {
                    next = Some(Screen::Play { game_id: *game_id });
                }
            }
        }

        if let Some(next) = next {
            self.set_screen(next);
        }
    }
}
