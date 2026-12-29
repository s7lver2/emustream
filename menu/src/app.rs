//! CLI, exportación de frames y selftest.
//!
//! Uso:
//! ```text
//! emustream-menu                     # ventana real (winit/softbuffer; SDL2 con --features sdl2)
//! emustream-menu --fullscreen        # ventana a pantalla completa
//! emustream-menu --frames 30         # modo humo: presenta 30 frames y sale
//! emustream-menu --selftest          # comprueba núcleo + render sin ventana
//! emustream-menu --export-frames out # escribe out/*.png (13 estados)
//! emustream-menu --demo laptop-off   # ok | laptop-off | failure | offline
//! emustream-menu --ctl /usr/local/bin/emustreamctl
//! ```

use std::path::{Path, PathBuf};

use crate::core::game::Library;
use crate::core::state::Screen;
use crate::emulator::{DemoMode, SaveInfo};
use crate::render::assets::Assets;
use crate::render::framebuffer::Framebuffer;
use crate::render::ui::{render_screen, UiContext};

pub const EXPORT_WIDTH: u32 = 1280;
pub const EXPORT_HEIGHT: u32 = 720;

#[derive(Debug, Clone)]
pub struct Cli {
    pub selftest: bool,
    pub export_frames: Option<PathBuf>,
    pub demo: DemoMode,
    pub ctl: Option<PathBuf>,
    pub assets: Option<PathBuf>,
    pub games: Option<PathBuf>,
    pub queue_dir: Option<PathBuf>,
    pub window: bool,
    /// Abrir la ventana a pantalla completa (en KMSDRM es siempre así).
    pub fullscreen: bool,
    /// Modo humo: presentar N frames reales y salir con 0.
    pub frames: Option<u32>,
}

impl Default for Cli {
    fn default() -> Self {
        Self {
            selftest: false,
            export_frames: None,
            demo: DemoMode::Ok,
            ctl: None,
            assets: None,
            games: None,
            queue_dir: None,
            window: true,
            fullscreen: false,
            frames: None,
        }
    }
}

pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Cli, String> {
    let mut cli = Cli::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--selftest" => cli.selftest = true,
            "--window" => cli.window = true,
            "--fullscreen" => cli.fullscreen = true,
            "--frames" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--frames necesita un número de frames".to_string())?;
                let n: u32 = value
                    .parse()
                    .map_err(|_| format!("--frames necesita un entero positivo: {value}"))?;
                if n == 0 {
                    return Err("--frames necesita un número mayor que 0".to_string());
                }
                cli.frames = Some(n);
            }
            "--export-frames" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--export-frames necesita un directorio".to_string())?;
                cli.export_frames = Some(PathBuf::from(value));
            }
            "--demo" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--demo necesita ok|laptop-off|failure|offline".to_string())?;
                cli.demo = match value.as_str() {
                    "ok" => DemoMode::Ok,
                    "laptop-off" => DemoMode::LaptopOff,
                    "failure" => DemoMode::Failure,
                    "offline" => DemoMode::Offline,
                    other => return Err(format!("modo demo desconocido: {other}")),
                };
            }
            "--ctl" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--ctl necesita una ruta".to_string())?;
                cli.ctl = Some(PathBuf::from(value));
            }
            "--assets" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--assets necesita una ruta".to_string())?;
                cli.assets = Some(PathBuf::from(value));
            }
            "--games" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--games necesita una ruta".to_string())?;
                cli.games = Some(PathBuf::from(value));
            }
            "--queue-dir" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--queue-dir necesita una ruta".to_string())?;
                cli.queue_dir = Some(PathBuf::from(value));
            }
            "-h" | "--help" => {
                print_usage();
                std::process::exit(0);
            }
            other => return Err(format!("opción desconocida: {other}")),
        }
    }
    Ok(cli)
}

pub fn print_usage() {
    println!("emustream-menu — menú de consola");
    println!("\n--selftest                 comprueba núcleo y render sin ventana");
    println!("--export-frames <dir>      escribe 13 PNG de 1280x720 en <dir>");
    println!("--demo <modo>              ok | laptop-off | failure | offline (por defecto: ok)");
    println!("--ctl <ruta>                      usa emustreamctl (por defecto: demo)");
    println!("--assets <ruta>           carpeta con fonts/ y covers/");
    println!("--games <ruta>            otro games.json");
    println!("--queue-dir <ruta>        cola local de avisos");
    println!("--window                  abre la ventana (por defecto)");
    println!("--fullscreen              abre la ventana a pantalla completa");
    println!("--frames <N>              modo humo: presenta N frames y sale con 0");
    println!();
    println!("Controles: flechas/Z o Intro (A), Escape o Retroceso (B), X mando, Y ayuda,");
    println!("Q/E pestañas, M menú, F10 o Escape en Inicio para cerrar la ventana.");
    println!("En la Raspberry Pi se compila con --features sdl2 (ver docs/SDL2_BACKEND.md).");
}

pub fn load_library(external: Option<&Path>) -> Result<Library, String> {
    match external {
        Some(path) => Library::load(path),
        None => Library::embedded(),
    }
}

pub fn default_assets_root(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        if path.join("fonts").exists() || path.join("assets/fonts").exists() {
            return Ok(path.to_path_buf());
        }
        return Err(format!("no encuentro fuentes en {}", path.display()));
    }
    let mut candidates: Vec<PathBuf> = vec![PathBuf::from("assets"), PathBuf::from("menu/assets")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.to_path_buf());
            candidates.push(dir.join("assets"));
            candidates.push(dir.join("menu/assets"));
        }
    }
    for candidate in candidates {
        if candidate.join("fonts").exists() || candidate.join("assets/fonts").exists() {
            return Ok(candidate);
        }
    }
    Err("No encuentro assets/fonts. Usa --assets <ruta>.".to_string())
}

fn save_png(fb: &Framebuffer, path: &Path) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{e}"))?;
    let mut encoder = png::Encoder::new(file, fb.w, fb.h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| format!("PNG: {e}"))?;
    writer
        .write_image_data(&fb.px)
        .map_err(|e| format!("PNG: {e}"))?;
    writer.finish().map_err(|e| format!("PNG: {e}"))
}

fn frame_context(now: f32) -> UiContext {
    UiContext::with_power(true, "13:15", now, None, false)
}

/// Exporta 13 estados del menú a `dir/*.png`. Devuelve el número de frames.
pub fn export_frames(dir: &Path) -> Result<usize, String> {
    let library = Library::embedded()?;
    let assets_root = default_assets_root(None)?;
    let assets = Assets::load(&assets_root, &library)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{e}"))?;

    let home = Screen::Home {
        tab: crate::core::game::Tab::All,
        selected: 0,
    };
    let home_classics = Screen::Home {
        tab: crate::core::game::Tab::Classics,
        selected: 2,
    };
    let home_portable = Screen::Home {
        tab: crate::core::game::Tab::Portable,
        selected: 4,
    };
    let home_pause = home.clone();
    let frames: Vec<(&str, Screen, Option<SaveInfo>, f32)> = vec![
        ("01-home-todos", home, None, 0.0),
        ("02-home-clasicos", home_classics, None, 0.0),
        ("03-home-portatil", home_portable, None, 0.0),
        ("04-pair", Screen::Pair { step: 1 }, None, 0.0),
        (
            "05-wake",
            Screen::Wake {
                game_id: 7,
                progress: 0.58,
                step: 2,
                cancelled: false,
            },
            None,
            1.2,
        ),
        (
            "06-play",
            Screen::Play { game_id: 3 },
            Some(SaveInfo {
                count: 2,
                last_label: Some("Manual 13:10".to_string()),
            }),
            0.0,
        ),
        (
            "07-error",
            Screen::Error {
                game_id: 7,
                kind: crate::core::state::ErrorKind::LaptopUnreachable,
                message: "El portátil no respondió. Comprueba que está encendido y con carga."
                    .to_string(),
                sent: false,
                queued: false,
            },
            None,
            0.0,
        ),
        (
            "08-no-portatil",
            Screen::NoLaptop {
                game_id: 7,
                tried: true,
                help_sent: true,
                queued: false,
            },
            None,
            0.0,
        ),
        ("09-ayuda", Screen::Help, None, 0.0),
        ("10-menu", Screen::Menu { selected: 0 }, None, 0.0),
        (
            "11-apagar-confirm",
            Screen::ShutdownConfirm {
                confirmed: false,
                message: String::new(),
            },
            None,
            0.0,
        ),
        ("12-control-fase5", Screen::Control, None, 0.0),
        (
            "13-pausa-bateria",
            Screen::Pause {
                resume: Box::new(home_pause),
                battery_pct: 8,
            },
            None,
            0.0,
        ),
    ];

    let mut count = 0;
    for (name, screen, saves, now) in frames {
        let mut fb = Framebuffer::new(EXPORT_WIDTH, EXPORT_HEIGHT);
        let ctx = frame_context(now);
        render_screen(&mut fb, &assets, &library, &screen, &ctx, saves.as_ref());
        let path = dir.join(format!("{name}.png"));
        save_png(&fb, &path)?;
        let check = image::open(&path).map_err(|e| format!("{e}"))?;
        if check.width() != EXPORT_WIDTH || check.height() != EXPORT_HEIGHT {
            return Err(format!("{} tiene dimensiones inesperadas", path.display()));
        }
        println!("  {} ({}x{})", path.display(), EXPORT_WIDTH, EXPORT_HEIGHT);
        count += 1;
    }
    Ok(count)
}

mod selftest;
mod session;
#[cfg(feature = "sdl2")]
mod sdl;
mod window;

/// Elige el backend de ventana en tiempo de compilación: SDL2 si se compiló
/// con `--features sdl2` (Raspberry Pi OS Lite) y winit + softbuffer si no.
fn run_window(cli: Cli) -> Result<u8, String> {
    #[cfg(feature = "sdl2")]
    {
        sdl::run(cli)
    }
    #[cfg(not(feature = "sdl2"))]
    {
        window::run(cli)
    }
}

pub fn run(args: Vec<String>) -> Result<u8, String> {
    let cli = parse_args(args)?;
    if cli.selftest {
        return selftest::run();
    }
    if let Some(dir) = cli.export_frames.clone() {
        let count = export_frames(&dir)?;
        println!("{} frames exportados en {}", count, dir.display());
        return Ok(0);
    }
    run_window(cli)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parsea_flags_de_ventana_y_humo() {
        let cli = parse_args(args(&["--fullscreen", "--frames", "30"])).expect("flags válidos");
        assert!(cli.fullscreen);
        assert_eq!(cli.frames, Some(30));
        assert!(!cli.selftest);

        let cli = parse_args(args(&[])).expect("por defecto");
        assert!(!cli.fullscreen);
        assert_eq!(cli.frames, None);
        assert!(cli.window);
    }

    #[test]
    fn rechaza_frames_invalidos_y_opciones_desconocidas() {
        assert!(parse_args(args(&["--frames"])).is_err());
        assert!(parse_args(args(&["--frames", "0"])).is_err());
        assert!(parse_args(args(&["--frames", "-3"])).is_err());
        assert!(parse_args(args(&["--frames", "abc"])).is_err());
        assert!(parse_args(args(&["--inventada"])).is_err());
    }

    #[test]
    fn parsea_rutas_y_demo() {
        let cli = parse_args(args(&[
            "--demo",
            "offline",
            "--ctl",
            "/usr/local/bin/emustreamctl",
            "--assets",
            "assets",
            "--games",
            "juegos.json",
            "--queue-dir",
            "cola",
        ]))
        .expect("flags con valor");
        assert_eq!(cli.demo, DemoMode::Offline);
        assert_eq!(
            cli.ctl.as_deref(),
            Some(Path::new("/usr/local/bin/emustreamctl"))
        );
        assert_eq!(cli.assets.as_deref(), Some(Path::new("assets")));
        assert_eq!(cli.games.as_deref(), Some(Path::new("juegos.json")));
        assert_eq!(cli.queue_dir.as_deref(), Some(Path::new("cola")));
    }
}
