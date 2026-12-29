//! Estados y textos de error. La máquina de estados vive en `engine`; aquí
//! solo se declaran los écreens y el significado de los fallos.

use crate::core::game::Tab;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    LaptopUnreachable,
    NotPaired,
    PermissionDenied,
    SaveConflict,
    EmulatorUnavailable,
    CtlUnavailable,
    Generic,
}

impl ErrorKind {
    pub fn from_code(code: &str) -> Self {
        match code {
            "laptop_unreachable" | "pc_unreachable" | "wake_unavailable" => Self::LaptopUnreachable,
            "not_paired" => Self::NotPaired,
            "permission_denied" => Self::PermissionDenied,
            "save_conflict" => Self::SaveConflict,
            "emulator_unavailable" | "missing_emulator" => Self::EmulatorUnavailable,
            "ctl_unavailable" | "internal_error" | "usage" => Self::CtlUnavailable,
            _ => Self::Generic,
        }
    }

    /// Consejo corto en español para la usuaria (nunca técnico).
    pub fn advice(self) -> &'static str {
        match self {
            ErrorKind::LaptopUnreachable => {
                "Comprueba que el portátil tiene carga y la tapa abierta. Puedes probar otra vez."
            }
            ErrorKind::NotPaired => "Pulsa X para conectar el mando y seguir.",
            ErrorKind::PermissionDenied => {
                "Esta orden necesita permisos de administrador. Pide ayuda a s7."
            }
            ErrorKind::SaveConflict => "Cierra el emulador y vuelve a intentarlo.",
            ErrorKind::EmulatorUnavailable => {
                "El emulador no está disponible. Pide ayuda a s7 con un aviso."
            }
            ErrorKind::CtlUnavailable => {
                "El servicio no respondió. El aviso se guardará en la consola."
            }
            ErrorKind::Generic => "No has roto nada. Puede ser un fallo momentáneo.",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Screen {
    /// Retícula y detalle. `selected` es el índice dentro de la pestaña.
    Home { tab: Tab, selected: usize },
    /// Emparejado de mando, 3 pasos.
    Pair { step: u8 },
    /// Preparando juego / despertar portátil.
    Wake {
        game_id: u32,
        progress: f32,
        step: u8,
        cancelled: bool,
    },
    /// Juego abierto / emulador en marcha.
    Play { game_id: u32 },
    /// Fallo con aviso. `sent`/`queued` reflejan el envío al PC.
    Error {
        game_id: u32,
        kind: ErrorKind,
        message: String,
        sent: bool,
        queued: bool,
    },
    /// El portátil no responde (pantalla 09 del mockup).
    NoLaptop {
        game_id: u32,
        tried: bool,
        help_sent: bool,
        queued: bool,
    },
    /// Ayuda general (Y).
    Help,
    /// Control en directo: placeholder de fase 5.
    Control,
    /// Menú anidado (MENÚ): Apagar, Ayuda, Control (fase 5), Cerrar.
    Menu { selected: usize },
    /// Apagado con confirmación anidada.
    ShutdownConfirm { confirmed: bool, message: String },
    /// Pausa por batería o por falta de alimentación.
    Pause {
        resume: Box<Screen>,
        battery_pct: u8,
    },
}

impl Screen {
    pub fn game_id(&self) -> Option<u32> {
        match self {
            Screen::Wake { game_id, .. }
            | Screen::Play { game_id }
            | Screen::Error { game_id, .. }
            | Screen::NoLaptop { game_id, .. } => Some(*game_id),
            Screen::Home { .. } | Screen::Pair { .. } | Screen::Help | Screen::Control => None,
            Screen::Menu { .. } | Screen::ShutdownConfirm { .. } | Screen::Pause { .. } => None,
        }
    }
}
