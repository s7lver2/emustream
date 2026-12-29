//! Ventana de escritorio: winit 0.30 + softbuffer.
//!
//! Es el backend por defecto (sin la feature `sdl2`). En la Raspberry Pi OS
//! Lite se compila el backend SDL2 (`app/sdl.rs`, ver docs/SDL2_BACKEND.md);
//! ambos comparten `Session` (lógica, entrada y render a 1280x720) y solo
//! cambian la ventana y la forma de presentar el framebuffer.
//!
//! Bucle eficiente: `ControlFlow::WaitUntil`. Con animación (pantalla de
//! preparación o transición) se repinta a ~30 fps; en reposo solo se despierta
//! una vez por segundo para ver si cambió el minuto del reloj y no se pinta
//! nada si no cambió.

// Con la feature `sdl2` este backend no se usa, pero se sigue compilando y
// probando para no pudrirse.
#![cfg_attr(feature = "sdl2", allow(dead_code))]

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};

use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{Fullscreen, Window, WindowId};

use crate::app::session::{Outcome, Session};
use crate::app::Cli;
use crate::render::framebuffer::{Framebuffer, HEIGHT, WIDTH};

/// ~30 fps: suficiente para el spinner y el reloj; deja respirar a la Pi.
const FRAME_INTERVAL: Duration = Duration::from_millis(33);
/// Espera máxima en reposo: revisa el reloj una vez por segundo.
const IDLE_WAIT: Duration = Duration::from_secs(1);
/// Tope del modo humo (`--frames N`) para no dejar procesos colgados.
const SMOKE_TIMEOUT: Duration = Duration::from_secs(20);

/// Pasa un framebuffer RGBA8 al formato de softbuffer (`0x00RRGGBB`) y lo
/// escala por vecino más cercano al tamaño físico de la ventana. Si el tamaño
/// coincide (1280x720), la conversión es directa sin escalado.
pub fn present_framebuffer_argb(fb: &Framebuffer, out: &mut [u32], width: u32, height: u32) {
    if width == 0 || height == 0 || fb.w == 0 || fb.h == 0 {
        return;
    }
    let count = width as usize * height as usize;
    if out.len() < count || fb.px.len() < (fb.w as usize * fb.h as usize * 4) {
        return;
    }
    let out = &mut out[..count];
    if fb.w == width && fb.h == height {
        for (dst, px) in out.iter_mut().zip(fb.px.chunks_exact(4)) {
            *dst = rgb(px[0], px[1], px[2]);
        }
        return;
    }
    for y in 0..height {
        let sy = ((y as u64 * fb.h as u64) / height as u64) as usize;
        let src_row = sy * fb.w as usize * 4;
        let dst_row = y as usize * width as usize;
        for x in 0..width {
            let sx = ((x as u64 * fb.w as u64) / width as u64) as usize;
            let i = src_row + sx * 4;
            out[dst_row + x as usize] = rgb(fb.px[i], fb.px[i + 1], fb.px[i + 2]);
        }
    }
}

#[inline]
fn rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

struct WindowState {
    window: Rc<Window>,
    /// Contexto de softbuffer; se conserva vivo mientras exista la superficie.
    _context: Context<Rc<Window>>,
    surface: Surface<Rc<Window>, Rc<Window>>,
    size: (u32, u32),
}

struct DesktopApp {
    session: Session,
    window: Option<WindowState>,
    fullscreen: bool,
    frames_limit: Option<u32>,
    frames_presented: u32,
    presented_once: bool,
    started: Instant,
    last_tick: Instant,
    quit: bool,
    error: Option<String>,
}

impl DesktopApp {
    fn new(session: Session, fullscreen: bool, frames_limit: Option<u32>) -> Self {
        let now = Instant::now();
        Self {
            session,
            window: None,
            fullscreen,
            frames_limit,
            frames_presented: 0,
            presented_once: false,
            started: now,
            last_tick: now,
            quit: false,
            error: None,
        }
    }

    fn create_window(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let mut attrs = Window::default_attributes()
            .with_title("emustream")
            .with_inner_size(LogicalSize::new(WIDTH as f64, HEIGHT as f64))
            .with_min_inner_size(LogicalSize::new(640.0, 360.0));
        if self.fullscreen {
            attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        let window = event_loop
            .create_window(attrs)
            .map_err(|e| format!("no pude crear la ventana: {e}"))?;
        // Consola: sin cursor de ratón.
        window.set_cursor_visible(false);
        let window = Rc::new(window);
        let context = Context::new(window.clone())
            .map_err(|e| format!("softbuffer: no pude crear el contexto: {e}"))?;
        let surface = Surface::new(&context, window.clone())
            .map_err(|e| format!("softbuffer: no pude crear la superficie: {e}"))?;
        window.request_redraw();
        self.window = Some(WindowState {
            window,
            _context: context,
            surface,
            size: (0, 0),
        });
        Ok(())
    }

    /// Renderiza un frame y lo presenta. Devuelve `Ok(true)` si se presentó.
    fn draw(&mut self) -> Result<bool, String> {
        let Some(state) = self.window.as_mut() else {
            return Ok(false);
        };
        let size = state.window.inner_size();
        if size.width == 0 || size.height == 0 {
            // Ventana minimizada: no hay superficie que pintar.
            return Ok(false);
        }
        let (w, h) = (size.width, size.height);
        if state.size != (w, h) {
            let nw = NonZeroU32::new(w).ok_or_else(|| "ventana con ancho 0".to_string())?;
            let nh = NonZeroU32::new(h).ok_or_else(|| "ventana con alto 0".to_string())?;
            state
                .surface
                .resize(nw, nh)
                .map_err(|e| format!("softbuffer: no pude redimensionar: {e}"))?;
            state.size = (w, h);
        }

        let fb = self.session.render();
        let mut buffer = state
            .surface
            .buffer_mut()
            .map_err(|e| format!("softbuffer: no pude obtener el buffer: {e}"))?;
        present_framebuffer_argb(fb, &mut buffer, w, h);
        state.window.pre_present_notify();
        buffer
            .present()
            .map_err(|e| format!("softbuffer: no pude presentar: {e}"))?;
        Ok(true)
    }
}

impl ApplicationHandler for DesktopApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        if let Err(err) = self.create_window(event_loop) {
            self.error = Some(err);
            self.quit = true;
            event_loop.exit();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if self.quit {
            return;
        }
        match event {
            WindowEvent::CloseRequested => {
                self.quit = true;
                event_loop.exit();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                // Ignorar repetición automática: una pulsación = una acción.
                if event.state != ElementState::Pressed || event.repeat {
                    return;
                }
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                if self.session.handle_key(code) == Outcome::Quit {
                    self.quit = true;
                    event_loop.exit();
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(state) = &self.window {
                    state.window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => match self.draw() {
                Ok(presented) => {
                    if presented {
                        self.frames_presented = self.frames_presented.saturating_add(1);
                        self.presented_once = true;
                    }
                    if matches!(self.frames_limit, Some(n) if self.frames_presented >= n) {
                        self.quit = true;
                        event_loop.exit();
                    }
                }
                Err(err) => {
                    self.error = Some(err);
                    self.quit = true;
                    event_loop.exit();
                }
            },
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.quit {
            event_loop.exit();
            return;
        }
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_tick).as_secs_f32();
        self.last_tick = now;
        self.session.tick(dt);

        let smoke_pending = matches!(self.frames_limit, Some(n) if self.frames_presented < n);
        if smoke_pending && now.saturating_duration_since(self.started) > SMOKE_TIMEOUT {
            self.error = Some(format!(
                "modo humo: solo se presentaron {} de {} frames en {} s",
                self.frames_presented,
                self.frames_limit.unwrap_or(0),
                SMOKE_TIMEOUT.as_secs()
            ));
            event_loop.exit();
            return;
        }

        let animating = self.session.animating();
        let needs_frame =
            self.session.is_dirty() || !self.presented_once || animating || smoke_pending;
        if needs_frame {
            if let Some(state) = &self.window {
                state.window.request_redraw();
            }
        }
        if animating || smoke_pending {
            event_loop.set_control_flow(ControlFlow::WaitUntil(now + FRAME_INTERVAL));
        } else {
            // En reposo no se repinta: solo se despierta para revisar el reloj.
            event_loop.set_control_flow(ControlFlow::WaitUntil(now + IDLE_WAIT));
        }
    }
}

/// Abre la ventana real (winit + softbuffer) y ejecuta el menú hasta que se
/// cierra, se pulsa F10/Escape en Inicio o el motor confirma el apagado.
pub fn run(cli: Cli) -> Result<u8, String> {
    let session = Session::new(&cli)?;
    let event_loop =
        EventLoop::new().map_err(|e| format!("no pude iniciar la ventana (winit): {e}"))?;
    let mut app = DesktopApp::new(session, cli.fullscreen, cli.frames);
    event_loop.set_control_flow(ControlFlow::Wait);
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("fallo del bucle de la ventana: {e}"))?;
    if let Some(err) = app.error.take() {
        return Err(err);
    }
    if let Some(n) = app.frames_limit {
        if app.frames_presented < n {
            return Err(format!(
                "modo humo: solo se presentaron {} de {} frames",
                app.frames_presented, n
            ));
        }
        println!(
            "modo humo: {} frames presentados en la ventana ({}x{})",
            app.frames_presented, WIDTH, HEIGHT
        );
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::framebuffer::Color;

    #[test]
    fn convierte_rgba_a_rrggbb_sin_escalar() {
        let mut fb = Framebuffer::new(2, 2);
        fb.px.copy_from_slice(&[
            255, 0, 0, 255, // rojo
            0, 255, 0, 255, // verde
            0, 0, 255, 255, // azul
            16, 17, 21, 255, // fondo
        ]);
        let mut out = vec![0u32; 4];
        present_framebuffer_argb(&fb, &mut out, 2, 2);
        assert_eq!(out, vec![0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0x0010_1115]);
    }

    #[test]
    fn escala_por_vecino_mas_cercano() {
        let mut fb = Framebuffer::new(2, 1);
        fb.clear(Color::rgb(255, 0, 0));
        fb.blend_pixel(1, 0, Color::rgb(0, 0, 255));
        // 2x1 -> 4x2: cada píxel ocupa un bloque de 2x2.
        let mut out = vec![0u32; 8];
        present_framebuffer_argb(&fb, &mut out, 4, 2);
        assert_eq!(
            out,
            vec![
                0x00FF_0000, 0x00FF_0000, 0x0000_00FF, 0x0000_00FF, 0x00FF_0000, 0x00FF_0000,
                0x0000_00FF, 0x0000_00FF
            ]
        );
    }

    #[test]
    fn no_pinta_si_el_destino_es_demasiado_pequeno_o_nulo() {
        let fb = Framebuffer::new(2, 2);
        let mut out = vec![7u32; 3];
        present_framebuffer_argb(&fb, &mut out, 2, 2);
        assert_eq!(out, vec![7u32; 3]);
    }
}
