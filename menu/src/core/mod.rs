//! Núcleo del menú: datos, entrada, estados y máquina de transiciones.
//!
//! Este módulo no abre ventanas ni habla con el sistema: se puede probar con
//! `cargo test` y con `emustream-menu --selftest` en cualquier equipo.

pub mod engine;
pub mod game;
pub mod input;
pub mod sanitize;
pub mod state;

pub use crate::emulator::{AlertDraft, Backend, CtlError, Demo, DemoMode, QueuedAlert, SaveInfo};
pub use engine::{AppCore, PowerInfo, PowerSource};
pub use game::{Game, Library, Source, Tab};
pub use input::{AxisLatch, Input, InputMap, InputSource, Key};
pub use sanitize::sanitize_logs;
pub use state::{ErrorKind, Screen};
