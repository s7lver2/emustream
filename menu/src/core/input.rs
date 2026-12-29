//! Entrada abstracta: teclado y mando genérico.
//!
//! El menú no conoce marcas ni modelos. Un mando desconocido se trata como
//! genérico: la interfadja dice «pulsa abajo» para aceptar y «derecha» para
//! volver, y esas teclas también aceptan/vuelven en diálogos. En la Raspberry
//! el backend SDL2 traduce `SDL_GameController` a este modelo (ver
//! docs/SDL2_BACKEND.md); en escritorio el teclado cubre las pruebas.

use winit::keyboard::KeyCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    Q,
    E,
    Menu,
    Select,
    Start,
    Pause,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputSource {
    Keyboard,
    Gamepad,
}

/// Mapa de controles activo. `generic` indica mando no identificado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputMap {
    source: InputSource,
    generic: bool,
}

impl InputMap {
    pub fn keyboard() -> Self {
        Self {
            source: InputSource::Keyboard,
            generic: false,
        }
    }

    pub fn gamepad() -> Self {
        Self {
            source: InputSource::Gamepad,
            generic: false,
        }
    }

    pub fn generic_gamepad() -> Self {
        Self {
            source: InputSource::Gamepad,
            generic: true,
        }
    }

    pub fn source(&self) -> InputSource {
        self.source
    }

    pub fn is_generic(&self) -> bool {
        self.generic
    }

    pub fn key(code: KeyCode) -> Option<Input> {
        match code {
            KeyCode::ArrowUp => Some(Input::Up),
            KeyCode::ArrowDown => Some(Input::Down),
            KeyCode::ArrowLeft => Some(Input::Left),
            KeyCode::ArrowRight => Some(Input::Right),
            KeyCode::KeyZ | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                Some(Input::A)
            }
            KeyCode::Backspace | KeyCode::Escape => Some(Input::B),
            KeyCode::KeyX => Some(Input::X),
            KeyCode::KeyY => Some(Input::Y),
            KeyCode::KeyQ => Some(Input::Q),
            KeyCode::KeyE => Some(Input::E),
            KeyCode::KeyM => Some(Input::Menu),
            KeyCode::KeyS => Some(Input::Select),
            KeyCode::KeyP => Some(Input::Pause),
            KeyCode::KeyR => Some(Input::Start),
            _ => None,
        }
    }

    /// Botones genéricos de un mando SDL/gamepad. Los índices 0-3 son A/B/X/Y
    /// en el esquema Xbox/SDL; el resto se documenta en docs/SDL2_BACKEND.md.
    pub fn gamepad_button(button: u32) -> Option<Input> {
        match button {
            0 => Some(Input::A),
            1 => Some(Input::B),
            2 => Some(Input::X),
            3 => Some(Input::Y),
            6 | 7 => Some(Input::Menu),
            8 => Some(Input::Select),
            9 => Some(Input::Pause),
            10 => Some(Input::Up),
            11 => Some(Input::Down),
            12 => Some(Input::Left),
            13 => Some(Input::Right),
            _ => None,
        }
    }

    /// Eje 0 = horizontal, eje 1 = vertical. Umbral 0,6 para evitar jitter.
    pub fn gamepad_axis(axis: u32, value: f32) -> Option<Input> {
        if value > 0.6 {
            match axis {
                0 => Some(Input::Right),
                1 => Some(Input::Down),
                _ => None,
            }
        } else if value < -0.6 {
            match axis {
                0 => Some(Input::Left),
                1 => Some(Input::Up),
                _ => None,
            }
        } else {
            None
        }
    }

    /// Aceptar: A, o abajo si el mando es genérico.
    pub fn accepts(&self, input: Input) -> bool {
        input == Input::A || (self.generic && input == Input::Down)
    }

    /// Volver: B, o derecha si el mando es genérico.
    pub fn goes_back(&self, input: Input) -> bool {
        input == Input::B || (self.generic && input == Input::Right)
    }

    pub fn is_nav(&self, input: Input) -> bool {
        matches!(input, Input::Up | Input::Down | Input::Left | Input::Right)
    }
}
