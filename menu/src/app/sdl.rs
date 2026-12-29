//! Backend SDL2 (Raspberry Pi OS Lite con KMSDRM y también escritorio con SDL2).
//!
//! Se compila con `--features sdl2`; sin esa feature el binario usa winit +
//! softbuffer (`app/window.rs`). Comparte con el backend de escritorio toda la
//! lógica de `Session`: aquí solo se crea la ventana/renderer de SDL2, se leen
//! eventos (teclado y `SDL_GameController`) y se sube el framebuffer de
//! 1280x720 como textura; el renderer la escala al panel (en KMSDRM la ventana
//! es siempre a pantalla completa).
//!
//! En la Pi OS Lite no hay X11/Wayland: el arranque real usa
//! `SDL_VIDEODRIVER=kmsdrm` y `SDL_AUDIODRIVER=dummy`. Ver docs/SDL2_BACKEND.md.

use std::time::{Duration, Instant};

use sdl2::controller::{Axis, Button, GameController};
use sdl2::event::Event;
use sdl2::keyboard::Keycode;
use sdl2::pixels::PixelFormatEnum;
use sdl2::rect::Rect;
use sdl2::render::{Texture, WindowCanvas};
use sdl2::GameControllerSubsystem;

use crate::app::session::{Outcome, Session};
use crate::app::Cli;
use crate::core::input::{InputMap, Key};
use crate::render::framebuffer::{HEIGHT, WIDTH};

/// Ritmo de animación (~30 fps), igual que en el backend de escritorio.
const FRAME_INTERVAL: Duration = Duration::from_millis(33);
/// Espera en reposo (sin animación): el reloj solo cambia una vez por minuto.
const IDLE_WAIT_MS: u32 = 500;
/// Tope del modo humo (`--frames N`) para no dejar procesos colgados.
const SMOKE_TIMEOUT: Duration = Duration::from_secs(20);

/// Traduce un `Keycode` de SDL2 a la tecla lógica del menú (mismo mapa que
/// winit; ver docs/SDL2_BACKEND.md).
fn sdl_key_to_key(code: Keycode) -> Option<Key> {
    match code {
        Keycode::UP => Some(Key::Up),
        Keycode::DOWN => Some(Key::Down),
        Keycode::LEFT => Some(Key::Left),
        Keycode::RIGHT => Some(Key::Right),
        Keycode::Z => Some(Key::Z),
        Keycode::RETURN | Keycode::KP_ENTER => Some(Key::Enter),
        Keycode::SPACE => Some(Key::Space),
        Keycode::BACKSPACE => Some(Key::Backspace),
        Keycode::ESCAPE => Some(Key::Escape),
        Keycode::X => Some(Key::X),
        Keycode::Y => Some(Key::Y),
        Keycode::Q => Some(Key::Q),
        Keycode::E => Some(Key::E),
        Keycode::M => Some(Key::M),
        Keycode::S => Some(Key::S),
        Keycode::P => Some(Key::P),
        Keycode::R => Some(Key::R),
        Keycode::F10 => Some(Key::F10),
        _ => None,
    }
}

/// Índice `SDL_GameControllerButton` (0-14) del botón pulsado. Debe coincidir
/// con `InputMap::gamepad_button`; los botones extra (Misc1, Paddle, Touchpad)
/// no tienen acción en el menú.
fn sdl_button_index(button: Button) -> Option<u32> {
    match button {
        Button::A => Some(0),
        Button::B => Some(1),
        Button::X => Some(2),
        Button::Y => Some(3),
        Button::Back => Some(4),
        Button::Guide => Some(5),
        Button::Start => Some(6),
        Button::LeftStick => Some(7),
        Button::RightStick => Some(8),
        Button::LeftShoulder => Some(9),
        Button::RightShoulder => Some(10),
        Button::DPadUp => Some(11),
        Button::DPadDown => Some(12),
        Button::DPadLeft => Some(13),
        Button::DPadRight => Some(14),
        _ => None,
    }
}

struct Controllers {
    subsystem: GameControllerSubsystem,
    open: Option<GameController>,
    warned_unmapped: bool,
}

impl Controllers {
    fn new(subsystem: GameControllerSubsystem) -> Self {
        Self {
            subsystem,
            open: None,
            warned_unmapped: false,
        }
    }

    fn is_open(&self) -> bool {
        self.open.is_some()
    }

    fn instance_id(&self) -> Option<u32> {
        self.open.as_ref().map(|pad| pad.instance_id())
    }

    /// Abre el primer mando reconocido por la base de `SDL_GameController` si
    /// no hay ninguno abierto.
    fn rescan(&mut self, session: &mut Session) {
        if self.open.is_some() {
            return;
        }
        let count = match self.subsystem.num_joysticks() {
            Ok(n) => n,
            Err(err) => {
                eprintln!("aviso: SDL2 no pudo contar mandos: {err}");
                return;
            }
        };
        for index in 0..count {
            if !self.subsystem.is_game_controller(index) {
                if !self.warned_unmapped {
                    eprintln!(
                        "aviso: mando {index} sin mapeo SDL_GameController; se ignora \
                         (puedes añadir un mapeo con SDL_GAMECONTROLLERCONFIG)"
                    );
                    self.warned_unmapped = true;
                }
                continue;
            }
            match self.subsystem.open(index) {
                Ok(pad) => {
                    eprintln!("mando: conectado «{}»", pad.name());
                    self.open = Some(pad);
                    session.set_map(InputMap::gamepad());
                    session.set_paired(true);
                    return;
                }
                Err(err) => eprintln!("aviso: no pude abrir el mando {index}: {err}"),
            }
        }
    }

    fn close_current(&mut self, session: &mut Session) {
        if let Some(pad) = self.open.take() {
            eprintln!("mando: desconectado «{}»", pad.name());
            session.set_map(InputMap::keyboard());
        }
    }
}

fn handle_event(event: Event, session: &mut Session, controllers: &mut Controllers) -> Outcome {
    match event {
        Event::Quit { .. } => Outcome::Quit,
        // La repetición automática del teclado se ignora: una pulsación = una acción.
        Event::KeyDown {
            keycode: Some(code),
            repeat: false,
            ..
        } => match sdl_key_to_key(code) {
            Some(key) => session.handle_key_logical(key),
            None => Outcome::Continue,
        },
        Event::ControllerDeviceAdded { .. } => {
            controllers.rescan(session);
            session.set_paired(controllers.is_open());
            Outcome::Continue
        }
        Event::ControllerDeviceRemoved { which, .. } => {
            // En SDL2 `which` es el instance_id del mando que se va.
            if controllers.instance_id() == Some(which) {
                controllers.close_current(session);
            }
            controllers.rescan(session);
            session.set_paired(controllers.is_open());
            Outcome::Continue
        }
        Event::ControllerButtonDown { which, button, .. } => {
            if controllers.instance_id() == Some(which) {
                match sdl_button_index(button) {
                    Some(index) => session.handle_gamepad_button(index),
                    None => Outcome::Continue,
                }
            } else {
                Outcome::Continue
            }
        }
        Event::ControllerAxisMotion {
            which,
            axis,
            value,
            ..
        } => {
            if controllers.instance_id() != Some(which) {
                return Outcome::Continue;
            }
            let index = match axis {
                Axis::LeftX => 0,
                Axis::LeftY => 1,
                _ => return Outcome::Continue,
            };
            // SDL2 da el eje en i16 (-32768..32767); `Session` aplica umbral y
            // flanco para que un empuje continuo no repita la dirección.
            let normalized = (value as f32 / 32767.0).clamp(-1.0, 1.0);
            session.handle_gamepad_axis(index, normalized)
        }
        _ => Outcome::Continue,
    }
}

fn show_frame(
    canvas: &mut WindowCanvas,
    texture: &mut Texture<'_>,
    rgba: &[u8],
) -> Result<(), String> {
    texture
        .update(None::<Rect>, rgba, (WIDTH * 4) as usize)
        .map_err(|e| format!("no pude actualizar la textura SDL2: {e}"))?;
    canvas.clear();
    canvas
        .copy(texture, None::<Rect>, None::<Rect>)
        .map_err(|e| format!("no pude copiar la textura SDL2: {e}"))?;
    canvas.present();
    Ok(())
}

/// Arranca la ventana SDL2 (en la Pi, a pantalla completa vía KMSDRM).
pub fn run(cli: Cli) -> Result<u8, String> {
    let mut session = Session::new(&cli)?;
    let frames_limit = cli.frames;

    let sdl = sdl2::init().map_err(|e| format!("SDL2 no disponible: {e}"))?;
    let video = sdl.video().map_err(|e| format!("SDL2 vídeo: {e}"))?;
    let driver = video.current_video_driver();
    // En KMSDRM no hay escritorio: la ventana es siempre a pantalla completa.
    let fullscreen = cli.fullscreen || driver.eq_ignore_ascii_case("kmsdrm");
    eprintln!(
        "SDL2: driver de vídeo «{driver}»; ventana {} (1280x720 escalado al panel)",
        if fullscreen {
            "a pantalla completa"
        } else {
            "de 1280x720"
        }
    );

    let mut builder = video.window("emustream", WIDTH, HEIGHT);
    if fullscreen {
        builder.fullscreen();
    } else {
        builder.position_centered();
    }
    let window = builder
        .build()
        .map_err(|e| format!("no pude crear la ventana SDL2: {e}"))?;

    let mut canvas = window
        .into_canvas()
        .present_vsync()
        .build()
        .map_err(|e| format!("no pude crear el renderer SDL2: {e}"))?;
    canvas.set_draw_color(sdl2::pixels::Color::RGB(0, 0, 0));
    let texture_creator = canvas.texture_creator();
    let mut texture = texture_creator
        // En little-endian (Pi y PC) RGBA32 tiene los bytes R,G,B,A en memoria,
        // igual que `Framebuffer::px`.
        .create_texture_streaming(PixelFormatEnum::RGBA32, WIDTH, HEIGHT)
        .map_err(|e| format!("no pude crear la textura SDL2: {e}"))?;

    let mut event_pump = sdl.event_pump().map_err(|e| format!("SDL2 eventos: {e}"))?;
    // Consola: sin cursor de ratón.
    sdl.mouse().show_cursor(false);

    let mut controllers = Controllers::new(
        sdl.game_controller()
            .map_err(|e| format!("SDL2 mandos: {e}"))?,
    );
    controllers.rescan(&mut session);
    session.set_paired(controllers.is_open());

    let started = Instant::now();
    let mut last_tick = started;
    let mut next_frame = started;
    let mut frames_presented: u32 = 0;
    let mut presented_once = false;
    let mut dirty = true;
    let mut quit = false;

    while !quit {
        if !session.core.running || session.core.power_off {
            break;
        }

        // 1. Avanzar el motor y el reloj.
        let now = Instant::now();
        let dt = now.saturating_duration_since(last_tick).as_secs_f32();
        last_tick = now;
        session.tick(dt);
        if session.take_dirty() {
            dirty = true;
        }

        let smoke_pending = matches!(frames_limit, Some(n) if frames_presented < n);
        if smoke_pending && now.saturating_duration_since(started) > SMOKE_TIMEOUT {
            return Err(format!(
                "modo humo: solo se presentaron {frames_presented} de {} frames en {} s",
                frames_limit.unwrap_or(0),
                SMOKE_TIMEOUT.as_secs()
            ));
        }
        let animating = session.animating();
        let should_draw = dirty || animating || smoke_pending || !presented_once;

        if should_draw {
            // Ritmo ~30 fps solo cuando hay animación, modo humo o primer frame.
            if animating || smoke_pending || !presented_once {
                let now = Instant::now();
                if next_frame > now {
                    std::thread::sleep(next_frame - now);
                }
            }
            // Re-avanzar tras la espera para que el frame use el tiempo real.
            let draw_now = Instant::now();
            let draw_dt = draw_now.saturating_duration_since(last_tick).as_secs_f32();
            last_tick = draw_now;
            session.tick(draw_dt);

            let fb = session.render();
            show_frame(&mut canvas, &mut texture, &fb.px)?;

            dirty = false;
            presented_once = true;
            frames_presented = frames_presented.saturating_add(1);
            if animating || smoke_pending {
                let after = Instant::now();
                next_frame = if next_frame + FRAME_INTERVAL > after {
                    next_frame + FRAME_INTERVAL
                } else {
                    after + FRAME_INTERVAL
                };
            }
            if frames_limit == Some(frames_presented) {
                break;
            }
        }

        // 2. Eventos: sin bloquear si hay animación o trabajo; en reposo se
        //    duerme hasta 0,5 s para no consumir CPU y revisar el reloj.
        //    Si algún evento ensució la sesión, hay que pintar ya (sin esperar).
        if session.take_dirty() {
            dirty = true;
        }
        let has_work = dirty
            || session.animating()
            || matches!(frames_limit, Some(n) if frames_presented < n);
        let first = if has_work {
            event_pump.poll_event()
        } else {
            event_pump.wait_event_timeout(IDLE_WAIT_MS)
        };
        if let Some(event) = first {
            let mut current = Some(event);
            while let Some(event) = current {
                if handle_event(event, &mut session, &mut controllers) == Outcome::Quit {
                    quit = true;
                    break;
                }
                current = event_pump.poll_event();
            }
        }
    }

    Ok(0)
}
