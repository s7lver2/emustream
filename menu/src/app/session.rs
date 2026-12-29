//! Sesión de menú compartida por los dos backends de ventana.
//!
//! `Session` une el núcleo (`AppCore`), los assets, el framebuffer de
//! 1280x720 y la entrada abstracta. No sabe nada de winit ni de SDL2: los
//! backends solo crean la ventana, leen eventos, llaman a `tick`/`render` y
//! presentan el framebuffer. Así la lógica se prueba en `cargo test` sin abrir
//! ninguna ventana.

// Cada backend usa un subconjunto de la API de `Session` (winit: `is_dirty`,
// `handle_key`...; SDL2: `take_dirty`, `handle_gamepad_*`...).
#![allow(dead_code)]

use std::time::Instant;

use winit::keyboard::KeyCode;

use crate::app::{default_assets_root, load_library, Cli};
use crate::core::engine::{AppCore, PowerSource};
use crate::core::input::{AxisLatch, Input, InputMap, Key};
use crate::core::state::Screen;
use crate::emulator::Backend;
use crate::render::assets::Assets;
use crate::render::framebuffer::{Framebuffer, HEIGHT, WIDTH};
use crate::render::ui::{render_screen, UiContext};

/// Qué hacer después de procesar una entrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// El menú sigue abierto.
    Continue,
    /// Hay que cerrar la ventana y salir con código 0 (F10, Escape en Inicio
    /// o apagado confirmado por el motor).
    Quit,
}

/// ¿Esta tecla cierra la ventana en esta pantalla?
///
/// F10 sale siempre. Escape es «volver» (B) en el menú, pero en Inicio no hay
/// a dónde volver, así que cierra la ventana.
pub fn key_quits(key: Key, screen: &Screen) -> bool {
    key == Key::F10 || (key == Key::Escape && matches!(screen, Screen::Home { .. }))
}

pub struct Session {
    pub core: AppCore,
    pub assets: Assets,
    pub fb: Framebuffer,
    map: InputMap,
    axis_x: AxisLatch,
    axis_y: AxisLatch,
    started: Instant,
    clock: String,
    paired: bool,
    dirty: bool,
}

impl Session {
    /// Construye la sesión a partir de los flags de CLI (`--games`, `--assets`,
    /// `--demo`, `--ctl`, `--queue-dir`).
    pub fn new(cli: &Cli) -> Result<Self, String> {
        let library = load_library(cli.games.as_deref())?;
        let assets_root = default_assets_root(cli.assets.as_deref())?;
        let assets = Assets::load(&assets_root, &library)?;
        let queue_dir = cli
            .queue_dir
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join("emustream-queue"));
        let backend = match cli.ctl.clone() {
            Some(ctl) => Backend::real(ctl),
            None => Backend::demo(cli.demo),
        };
        let core = AppCore::new(library, backend, queue_dir);
        let clock = core.clock();
        Ok(Self {
            core,
            assets,
            fb: Framebuffer::new(WIDTH, HEIGHT),
            map: InputMap::keyboard(),
            axis_x: AxisLatch::new(),
            axis_y: AxisLatch::new(),
            started: Instant::now(),
            clock,
            paired: true,
            dirty: true,
        })
    }

    /// Avanza el motor `dt` segundos y refresca el reloj. Marca `dirty` si
    /// cambia la pantalla o el minuto mostrado.
    pub fn tick(&mut self, dt: f32) {
        if dt > 0.0 && self.core.running {
            let before = self.core.screen().clone();
            // Un salto enorme (suspensión) no debe teletransportar la animación.
            self.core.tick(dt.min(1.0));
            if self.core.screen() != &before {
                self.dirty = true;
            }
        }
        let clock = self.core.clock();
        if clock != self.clock {
            self.clock = clock;
            self.dirty = true;
        }
    }

    /// ¿Hay animación en curso? Solo la pantalla de preparación (spinner y
    /// barra de progreso) y el desvanecimiento de transición la necesitan.
    pub fn animating(&self) -> bool {
        self.core.running
            && (matches!(self.core.screen(), Screen::Wake { .. }) || self.core.transition_active())
    }

    /// Hay que repintar (entrada, cambio de pantalla o de minuto).
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Lee y limpia el aviso de «hay que repintar».
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    pub fn clock(&self) -> &str {
        &self.clock
    }

    pub fn paired(&self) -> bool {
        self.paired
    }

    /// La cabecera muestra «Mando conectado» si hay mando (o teclado en
    /// escritorio) y «Conecta tu mando» si el backend SDL2 no ve ninguno.
    pub fn set_paired(&mut self, paired: bool) {
        if self.paired != paired {
            self.paired = paired;
            self.dirty = true;
        }
    }

    pub fn map(&self) -> InputMap {
        self.map
    }

    pub fn set_map(&mut self, map: InputMap) {
        self.map = map;
        self.dirty = true;
    }

    /// Renderiza la pantalla actual en `self.fb` (1280x720) y limpia `dirty`.
    pub fn render(&mut self) -> &Framebuffer {
        let now = self.started.elapsed().as_secs_f32();
        let (battery, charging) = match self.core.power.source {
            PowerSource::Battery => (self.core.power.battery_pct, self.core.power.charging),
            _ => (None, false),
        };
        let ctx = UiContext::with_power(self.paired, &self.clock, now, battery, charging);
        render_screen(
            &mut self.fb,
            &self.assets,
            &self.core.library,
            &self.core.screen,
            &ctx,
            self.core.saves.as_ref(),
        );
        self.dirty = false;
        &self.fb
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        match InputMap::key_from_code(code) {
            Some(key) => self.handle_key_logical(key),
            None => Outcome::Continue,
        }
    }

    /// Tecla lógica (winit y SDL2 comparten este camino).
    pub fn handle_key_logical(&mut self, key: Key) -> Outcome {
        if key_quits(key, &self.core.screen) {
            return Outcome::Quit;
        }
        match InputMap::key_from(key) {
            Some(input) => self.handle_input(input),
            None => Outcome::Continue,
        }
    }

    pub fn handle_input(&mut self, input: Input) -> Outcome {
        if !self.core.running || self.core.power_off {
            return Outcome::Quit;
        }
        self.core.handle(input, self.map);
        self.dirty = true;
        if !self.core.running || self.core.power_off {
            Outcome::Quit
        } else {
            Outcome::Continue
        }
    }

    /// Botón de mando con índice `SDL_GameControllerButton` (0-14).
    pub fn handle_gamepad_button(&mut self, button: u32) -> Outcome {
        match InputMap::gamepad_button(button) {
            Some(input) => self.handle_input(input),
            None => Outcome::Continue,
        }
    }

    /// Eje del stick izquierdo: 0 = horizontal (X), 1 = vertical (Y), valor
    /// normalizado a [-1, 1]. Solo dispara al cruzar el umbral.
    pub fn handle_gamepad_axis(&mut self, axis: u32, value: f32) -> Outcome {
        let latch = match axis {
            0 => &mut self.axis_x,
            1 => &mut self.axis_y,
            _ => return Outcome::Continue,
        };
        match latch.update(axis, value) {
            Some(input) => self.handle_input(input),
            None => Outcome::Continue,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::game::Tab;
    use crate::emulator::DemoMode;

    fn session_demo() -> Session {
        let queue = std::env::temp_dir().join(format!(
            "emustream-session-test-{}",
            std::process::id()
        ));
        let cli = Cli {
            demo: DemoMode::Ok,
            queue_dir: Some(queue),
            ..Cli::default()
        };
        Session::new(&cli).expect("sesión demo")
    }

    #[test]
    fn f10_sale_siempre_y_escape_solo_en_inicio() {
        let home = Screen::Home {
            tab: Tab::All,
            selected: 0,
        };
        let menu = Screen::Menu { selected: 0 };
        let help = Screen::Help;
        assert!(key_quits(Key::F10, &home));
        assert!(key_quits(Key::F10, &menu));
        assert!(key_quits(Key::Escape, &home));
        assert!(!key_quits(Key::Escape, &menu));
        assert!(!key_quits(Key::Escape, &help));
        assert!(!key_quits(Key::Z, &home));
    }

    #[test]
    fn sesion_navega_y_lanza_juego_con_teclado() {
        let mut s = session_demo();
        let _ = s.render();
        assert!(!s.is_dirty());

        // Derecha: 0 -> 1 en Inicio.
        assert_eq!(s.handle_key(KeyCode::ArrowRight), Outcome::Continue);
        assert!(matches!(s.core.screen(), Screen::Home { selected: 1, .. }));
        assert!(s.is_dirty());

        // A (Z) sobre un juego de consola -> Play.
        assert_eq!(s.handle_key(KeyCode::KeyZ), Outcome::Continue);
        assert!(matches!(s.core.screen(), Screen::Play { .. }));

        // B (Escape) vuelve a Inicio (no cierra).
        assert_eq!(s.handle_key(KeyCode::Escape), Outcome::Continue);
        assert!(matches!(s.core.screen(), Screen::Home { .. }));

        // Escape en Inicio sí cierra.
        assert_eq!(s.handle_key(KeyCode::Escape), Outcome::Quit);

        // F10 cierra desde cualquier pantalla.
        let mut s = session_demo();
        s.handle_key(KeyCode::KeyM);
        assert!(matches!(s.core.screen(), Screen::Menu { .. }));
        assert_eq!(s.handle_key(KeyCode::F10), Outcome::Quit);
    }

    #[test]
    fn sesion_sale_al_confirmar_apagado() {
        let mut s = session_demo();
        assert_eq!(s.handle_input(Input::Menu), Outcome::Continue);
        assert_eq!(s.handle_input(Input::A), Outcome::Continue);
        assert!(matches!(
            s.core.screen(),
            Screen::ShutdownConfirm { confirmed: false, .. }
        ));
        assert_eq!(s.handle_input(Input::A), Outcome::Quit);
        assert!(s.core.power_off);
        assert!(!s.core.running);
        assert!(s
            .core
            .demo_calls()
            .map(|calls| calls.iter().any(|c| c == "power:shutdown"))
            .unwrap_or(false));
    }

    #[test]
    fn sesion_mando_botones_y_ejes() {
        let mut s = session_demo();
        s.set_map(InputMap::gamepad());
        // D-pad abajo (12) en Inicio: baja de fila (0 -> 6).
        assert_eq!(s.handle_gamepad_button(12), Outcome::Continue);
        assert!(matches!(s.core.screen(), Screen::Home { selected: 6, .. }));
        // D-pad arriba (11): vuelve a 0.
        assert_eq!(s.handle_gamepad_button(11), Outcome::Continue);
        assert!(matches!(s.core.screen(), Screen::Home { selected: 0, .. }));
        // Botón A (0) lanza el juego seleccionado.
        assert_eq!(s.handle_gamepad_button(0), Outcome::Continue);
        assert!(matches!(s.core.screen(), Screen::Play { .. }));

        // Eje X: un empuje largo solo mueve una vez.
        let mut s = session_demo();
        assert_eq!(s.handle_gamepad_axis(0, 0.9), Outcome::Continue);
        assert!(matches!(s.core.screen(), Screen::Home { selected: 1, .. }));
        assert_eq!(s.handle_gamepad_axis(0, 0.9), Outcome::Continue);
        assert!(matches!(s.core.screen(), Screen::Home { selected: 1, .. }));
        // Soltar y volver a empujar: otro paso.
        s.handle_gamepad_axis(0, 0.0);
        assert_eq!(s.handle_gamepad_axis(0, 0.8), Outcome::Continue);
        assert!(matches!(s.core.screen(), Screen::Home { selected: 2, .. }));
    }

    #[test]
    fn tick_avanza_wake_y_reloj() {
        let mut s = session_demo();
        s.set_map(InputMap::gamepad());
        // Ir a la pestaña Del portátil y lanzar (Wake de 6 s).
        s.handle_input(Input::E);
        s.handle_input(Input::E);
        assert!(matches!(
            s.core.screen(),
            Screen::Home {
                tab: Tab::Portable,
                ..
            }
        ));
        s.handle_input(Input::A);
        assert!(matches!(s.core.screen(), Screen::Wake { .. }));
        assert!(s.animating());
        let _ = s.render();
        for _ in 0..8 {
            s.tick(1.0);
        }
        assert!(matches!(s.core.screen(), Screen::Play { .. }));
        // La transición a Play termina con otro tick y deja de animar.
        s.tick(1.0);
        assert!(!s.animating());
    }

    #[test]
    fn paired_se_refleja_en_dirty() {
        let mut s = session_demo();
        assert!(s.paired());
        let _ = s.render();
        assert!(!s.is_dirty());
        s.set_paired(false);
        assert!(s.is_dirty());
        assert!(!s.paired());
        let _ = s.render();
        s.set_paired(false);
        assert!(!s.is_dirty());
    }
}
