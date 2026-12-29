//! Entrada abstracta: teclado y mando genérico.
//!
//! El menú no conoce marcas ni modelos. Un mando desconocido se trata como
//! genérico: la interfaz dice «pulsa abajo» para aceptar y «derecha» para
//! volver, y esas teclas también aceptan/vuelven en diálogos. En la Raspberry
//! el backend SDL2 traduce `SDL_GameController` a este modelo (ver
//! docs/SDL2_BACKEND.md); en escritorio el teclado cubre las pruebas.
//!
//! Para no atar el modelo a winit, las teclas se pasan por `Key`: cada backend
//! (winit con `KeyCode`, SDL2 con `Keycode`) traduce primero a `Key` y aquí se
//! decide qué `Input` produce.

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

/// Teclas lógicas del menú, independientes del backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Z,
    Enter,
    Space,
    Backspace,
    Escape,
    X,
    Y,
    Q,
    E,
    M,
    S,
    P,
    R,
    /// Salir de la ventana desde cualquier pantalla; no es una acción del menú.
    F10,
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

    /// Traduce un `KeyCode` de winit a la tecla lógica del menú.
    pub fn key_from_code(code: KeyCode) -> Option<Key> {
        match code {
            KeyCode::ArrowUp => Some(Key::Up),
            KeyCode::ArrowDown => Some(Key::Down),
            KeyCode::ArrowLeft => Some(Key::Left),
            KeyCode::ArrowRight => Some(Key::Right),
            KeyCode::KeyZ => Some(Key::Z),
            KeyCode::Enter | KeyCode::NumpadEnter => Some(Key::Enter),
            KeyCode::Space => Some(Key::Space),
            KeyCode::Backspace => Some(Key::Backspace),
            KeyCode::Escape => Some(Key::Escape),
            KeyCode::KeyX => Some(Key::X),
            KeyCode::KeyY => Some(Key::Y),
            KeyCode::KeyQ => Some(Key::Q),
            KeyCode::KeyE => Some(Key::E),
            KeyCode::KeyM => Some(Key::M),
            KeyCode::KeyS => Some(Key::S),
            KeyCode::KeyP => Some(Key::P),
            KeyCode::KeyR => Some(Key::R),
            KeyCode::F10 => Some(Key::F10),
            _ => None,
        }
    }

    /// Traduce una tecla lógica al modelo de entrada.
    ///
    /// `F10` no genera `Input`: el bucle de ventana la usa para salir.
    pub fn key_from(key: Key) -> Option<Input> {
        match key {
            Key::Up => Some(Input::Up),
            Key::Down => Some(Input::Down),
            Key::Left => Some(Input::Left),
            Key::Right => Some(Input::Right),
            Key::Z | Key::Enter | Key::Space => Some(Input::A),
            Key::Backspace | Key::Escape => Some(Input::B),
            Key::X => Some(Input::X),
            Key::Y => Some(Input::Y),
            Key::Q => Some(Input::Q),
            Key::E => Some(Input::E),
            Key::M => Some(Input::Menu),
            Key::S => Some(Input::Select),
            Key::P => Some(Input::Pause),
            Key::R => Some(Input::Start),
            Key::F10 => None,
        }
    }

    /// Atajo de winit: `KeyCode` -> `Input`.
    pub fn key(code: KeyCode) -> Option<Input> {
        Self::key_from_code(code).and_then(Self::key_from)
    }

    /// Botones de `SDL_GameController` con los índices del esquema Xbox/SDL
    /// (`SDL_GameControllerButton`): 0-3 A/B/X/Y, 4 Back, 5 Guide, 6 Start,
    /// 7/8 sticks, 9/10 hombros, 11-14 cruceta. El detalle está en
    /// docs/SDL2_BACKEND.md.
    pub fn gamepad_button(button: u32) -> Option<Input> {
        match button {
            0 => Some(Input::A),
            1 => Some(Input::B),
            2 => Some(Input::X),
            3 => Some(Input::Y),
            4 => Some(Input::Select),
            5 | 6 => Some(Input::Menu),
            7 | 8 => Some(Input::Pause),
            9 => Some(Input::Q),
            10 => Some(Input::E),
            11 => Some(Input::Up),
            12 => Some(Input::Down),
            13 => Some(Input::Left),
            14 => Some(Input::Right),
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

/// Evita que un stick analógico repita la misma dirección sin parar.
///
/// El eje se «engancha» al cruzar 0,6 y solo suelta cuando vuelve a la zona
/// muerta (< 0,35); un cambio de dirección cruza el umbral directamente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AxisLatch {
    active: Option<Input>,
}

impl AxisLatch {
    pub fn new() -> Self {
        Self { active: None }
    }

    pub fn active(&self) -> Option<Input> {
        self.active
    }

    /// Devuelve `Some(input)` solo en el flanco que cruza el umbral.
    pub fn update(&mut self, axis: u32, value: f32) -> Option<Input> {
        let next = InputMap::gamepad_axis(axis, value);
        match next {
            Some(input) => {
                if self.active == Some(input) {
                    None
                } else {
                    self.active = Some(input);
                    Some(input)
                }
            }
            None => {
                if value.abs() < 0.35 {
                    self.active = None;
                }
                None
            }
        }
    }

    pub fn reset(&mut self) {
        self.active = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teclas_logicas_cubren_el_mapa_de_winit() {
        assert_eq!(InputMap::key_from(Key::Up), Some(Input::Up));
        assert_eq!(InputMap::key_from(Key::Down), Some(Input::Down));
        assert_eq!(InputMap::key_from(Key::Left), Some(Input::Left));
        assert_eq!(InputMap::key_from(Key::Right), Some(Input::Right));
        assert_eq!(InputMap::key_from(Key::Z), Some(Input::A));
        assert_eq!(InputMap::key_from(Key::Enter), Some(Input::A));
        assert_eq!(InputMap::key_from(Key::Space), Some(Input::A));
        assert_eq!(InputMap::key_from(Key::Escape), Some(Input::B));
        assert_eq!(InputMap::key_from(Key::Backspace), Some(Input::B));
        assert_eq!(InputMap::key_from(Key::Q), Some(Input::Q));
        assert_eq!(InputMap::key_from(Key::E), Some(Input::E));
        assert_eq!(InputMap::key_from(Key::M), Some(Input::Menu));
        assert_eq!(InputMap::key_from(Key::S), Some(Input::Select));
        assert_eq!(InputMap::key_from(Key::P), Some(Input::Pause));
        assert_eq!(InputMap::key_from(Key::R), Some(Input::Start));
        assert_eq!(InputMap::key_from(Key::F10), None);
    }

    #[test]
    fn keycode_de_winit_pasa_por_tecla_logica() {
        assert_eq!(
            InputMap::key_from_code(KeyCode::NumpadEnter),
            Some(Key::Enter)
        );
        assert_eq!(InputMap::key_from_code(KeyCode::F10), Some(Key::F10));
        assert_eq!(InputMap::key_from_code(KeyCode::KeyA), None);
        assert_eq!(InputMap::key(KeyCode::KeyY), Some(Input::Y));
        assert_eq!(InputMap::key(KeyCode::F10), None);
    }

    #[test]
    fn botones_sdl_mapean_al_esquema_xbox() {
        assert_eq!(InputMap::gamepad_button(0), Some(Input::A));
        assert_eq!(InputMap::gamepad_button(1), Some(Input::B));
        assert_eq!(InputMap::gamepad_button(2), Some(Input::X));
        assert_eq!(InputMap::gamepad_button(3), Some(Input::Y));
        assert_eq!(InputMap::gamepad_button(4), Some(Input::Select));
        assert_eq!(InputMap::gamepad_button(5), Some(Input::Menu));
        assert_eq!(InputMap::gamepad_button(6), Some(Input::Menu));
        assert_eq!(InputMap::gamepad_button(9), Some(Input::Q));
        assert_eq!(InputMap::gamepad_button(10), Some(Input::E));
        assert_eq!(InputMap::gamepad_button(11), Some(Input::Up));
        assert_eq!(InputMap::gamepad_button(12), Some(Input::Down));
        assert_eq!(InputMap::gamepad_button(13), Some(Input::Left));
        assert_eq!(InputMap::gamepad_button(14), Some(Input::Right));
        assert_eq!(InputMap::gamepad_button(15), None);
        assert_eq!(InputMap::gamepad_button(99), None);
    }

    #[test]
    fn latch_de_eje_solo_dispara_en_el_flanco() {
        let mut latch = AxisLatch::new();
        assert_eq!(latch.update(1, -0.8), Some(Input::Up));
        assert_eq!(latch.update(1, -0.95), None);
        // Zona intermedia: mantiene el enganche.
        assert_eq!(latch.update(1, -0.5), None);
        assert_eq!(latch.update(1, -0.7), None);
        // Vuelve a la zona muerta: se suelta.
        assert_eq!(latch.update(1, -0.2), None);
        assert_eq!(latch.active(), None);
        // Nuevo empuje: vuelve a disparar.
        assert_eq!(latch.update(1, -0.7), Some(Input::Up));
        // Cambio de dirección sin pasar por el centro.
        assert_eq!(latch.update(1, 0.8), Some(Input::Down));
        assert_eq!(latch.update(1, 0.9), None);
        assert_eq!(latch.update(0, 0.7), Some(Input::Right));
        assert_eq!(latch.update(0, 0.1), None);
        assert_eq!(latch.update(0, -0.7), Some(Input::Left));
        // Ejes no usados (2/3) no hacen nada.
        assert_eq!(latch.update(2, 0.9), None);
        latch.reset();
        assert_eq!(latch.active(), None);
    }
}
