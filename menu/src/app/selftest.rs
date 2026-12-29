//! Selftest sin ventana: navegación, filtros, transiciones, estados, cola,
//! apagado, batería, sanitización y render/export.

use std::path::{Path, PathBuf};

use crate::app::{default_assets_root, export_frames};
use crate::core::engine::{AppCore, PowerInfo};
use crate::core::game::{Library, Tab};
use crate::core::input::{Input, InputMap};
use crate::core::sanitize::sanitize_logs;
use crate::core::state::{ErrorKind, Screen};
use crate::emulator::{DemoMode, SaveInfo};
use crate::render::assets::Assets;
use crate::render::framebuffer::Framebuffer;
use crate::render::ui::{render_screen, UiContext};

struct Check {
    name: String,
    ok: bool,
    detail: String,
}

struct Runner {
    checks: Vec<Check>,
}

impl Runner {
    fn new() -> Self {
        Self { checks: Vec::new() }
    }

    fn ok(&mut self, name: &str, cond: bool, detail: impl Into<String>) {
        self.checks.push(Check {
            name: name.to_string(),
            ok: cond,
            detail: detail.into(),
        });
    }

    fn finish(self) -> Result<u8, String> {
        let failed: Vec<&Check> = self.checks.iter().filter(|c| !c.ok).collect();
        for check in &self.checks {
            let status = if check.ok { "PASS" } else { "FAIL" };
            println!("[{status}] {} — {}", check.name, check.detail);
        }
        println!();
        if failed.is_empty() {
            println!(
                "SELFTEST OK: {}/{} comprobaciones",
                self.checks.len(),
                self.checks.len()
            );
            Ok(0)
        } else {
            println!(
                "SELFTEST FAIL: {} de {} comprobaciones fallan",
                failed.len(),
                self.checks.len()
            );
            Ok(1)
        }
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("emustream-selftest-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("crear directorio temporal");
    dir
}

fn core(mode: DemoMode, queue: &Path) -> AppCore {
    AppCore::with_demo(mode, queue.to_path_buf())
}

fn press(core: &mut AppCore, input: Input) {
    core.handle(input, InputMap::keyboard());
}

fn screen_id(core: &AppCore) -> String {
    format!("{:?}", core.screen())
}

fn json_files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path())
                .filter(|path| path.extension().map(|ext| ext == "json").unwrap_or(false))
                .collect()
        })
        .unwrap_or_default()
}

fn main_checks(runner: &mut Runner, queue: &Path) {
    let library = Library::embedded().expect("biblioteca embebida");
    runner.ok(
        "12 juegos embebidos",
        library.len() == 12,
        format!("{} juegos", library.len()),
    );
    let ids: Vec<u32> = library.games().iter().map(|game| game.id).collect();
    runner.ok(
        "ids 1..12 en orden",
        ids == (1..=12).collect::<Vec<u32>>(),
        format!("{ids:?}"),
    );

    let all = library.indices(Tab::All);
    let classics = library.indices(Tab::Classics);
    let portable = library.indices(Tab::Portable);
    runner.ok(
        "pestaña Todos = 12",
        all.len() == 12,
        format!("{} índices", all.len()),
    );
    runner.ok(
        "Clásicos = 6 de consola",
        classics.len() == 6 && classics.iter().all(|&i| !library.games()[i].is_laptop()),
        format!("{classics:?}"),
    );
    runner.ok(
        "Del portátil = 6",
        portable.len() == 6 && portable.iter().all(|&i| library.games()[i].is_laptop()),
        format!("{portable:?}"),
    );
    runner.ok(
        "filtros sin solapes",
        classics.iter().all(|i| !portable.contains(i))
            && all.len() == classics.len() + portable.len(),
        "6 + 6 = 12",
    );

    // Navegación en la rejilla 6x2.
    let mut c = core(DemoMode::Ok, queue);
    press(&mut c, Input::Right);
    runner.ok(
        "derecha: 0 -> 1",
        matches!(c.screen(), Screen::Home { selected: 1, .. }),
        screen_id(&c),
    );
    press(&mut c, Input::Left);
    runner.ok(
        "izquierda: 1 -> 0",
        matches!(c.screen(), Screen::Home { selected: 0, .. }),
        screen_id(&c),
    );
    press(&mut c, Input::Down);
    runner.ok(
        "abajo salta 6: 0 -> 6",
        matches!(c.screen(), Screen::Home { selected: 6, .. }),
        screen_id(&c),
    );
    press(&mut c, Input::Up);
    runner.ok(
        "arriba salta -6: 6 -> 0",
        matches!(c.screen(), Screen::Home { selected: 0, .. }),
        screen_id(&c),
    );
    press(&mut c, Input::Right);
    for _ in 0..10 {
        press(&mut c, Input::Right);
    }
    runner.ok(
        "derecha no pasa del final",
        matches!(c.screen(), Screen::Home { selected: 11, .. }),
        screen_id(&c),
    );
    press(&mut c, Input::Left);
    for _ in 0..10 {
        press(&mut c, Input::Left);
    }
    runner.ok(
        "izquierda no pasa del inicio",
        matches!(c.screen(), Screen::Home { selected: 0, .. }),
        screen_id(&c),
    );

    // Clásicos: una sola fila, abajo no se salta.
    let mut c = core(DemoMode::Ok, queue);
    c.debug_set_screen(Screen::Home {
        tab: Tab::Classics,
        selected: 0,
    });
    press(&mut c, Input::Down);
    runner.ok(
        "Clásicos abajo no cambia (1 fila)",
        matches!(
            c.screen(),
            Screen::Home {
                tab: Tab::Classics,
                selected: 0,
                ..
            }
        ),
        screen_id(&c),
    );

    // Q/E conservan el juego seleccionado.
    let mut c = core(DemoMode::Ok, queue);
    c.debug_set_screen(Screen::Home {
        tab: Tab::All,
        selected: 7,
    });
    press(&mut c, Input::E);
    press(&mut c, Input::E);
    runner.ok(
        "E dos veces -> Del portátil con juego 7",
        matches!(
            c.screen(),
            Screen::Home {
                tab: Tab::Portable,
                selected: 0
            }
        ),
        screen_id(&c),
    );
    press(&mut c, Input::E);
    runner.ok(
        "E -> Todos conserva juego 7 (índice 6)",
        matches!(
            c.screen(),
            Screen::Home {
                tab: Tab::All,
                selected: 6,
                ..
            }
        ),
        screen_id(&c),
    );
    press(&mut c, Input::Q);
    runner.ok(
        "Q -> Del portátil: juego 7 es el primero",
        matches!(
            c.screen(),
            Screen::Home {
                tab: Tab::Portable,
                selected: 0
            }
        ),
        screen_id(&c),
    );
    press(&mut c, Input::Q);
    runner.ok(
        "Q -> Clásicos (juego 7 no está, selecciona 0)",
        matches!(
            c.screen(),
            Screen::Home {
                tab: Tab::Classics,
                selected: 0,
                ..
            }
        ),
        screen_id(&c),
    );
    press(&mut c, Input::Q);
    runner.ok(
        "Q -> Todos conserva juego 1 (índice 0)",
        matches!(
            c.screen(),
            Screen::Home {
                tab: Tab::All,
                selected: 0,
                ..
            }
        ),
        screen_id(&c),
    );
    press(&mut c, Input::E);
    press(&mut c, Input::E);
    press(&mut c, Input::E);
    runner.ok(
        "E cierra el ciclo y conserva juego 7",
        matches!(
            c.screen(),
            Screen::Home {
                tab: Tab::All,
                selected: 6,
                ..
            }
        ),
        screen_id(&c),
    );

    // Transición + lanzamiento de consola.
    let mut c = core(DemoMode::Ok, queue);
    press(&mut c, Input::A);
    runner.ok(
        "A consola -> Play",
        matches!(c.screen(), Screen::Play { game_id: 1 }),
        screen_id(&c),
    );
    runner.ok(
        "transición activa al cambiar",
        c.transition_active(),
        "fade 0,22 s",
    );
    c.tick(1.0);
    runner.ok("transición termina", !c.transition_active(), "tras 1 s");
    runner.ok(
        "guardados consultados (2 en demo)",
        c.saves.as_ref().map(|s| s.count == 2).unwrap_or(false),
        format!("{:?}", c.saves),
    );

    // Wake de portátil -> Play al completar.
    let mut c = core(DemoMode::Ok, queue);
    c.debug_set_screen(Screen::Home {
        tab: Tab::Portable,
        selected: 0,
    });
    press(&mut c, Input::A);
    runner.ok(
        "A portátil -> Wake",
        matches!(c.screen(), Screen::Wake { game_id: 7, .. }),
        screen_id(&c),
    );
    c.tick(6.1);
    runner.ok(
        "Wake termina -> Play",
        matches!(c.screen(), Screen::Play { game_id: 7 }),
        screen_id(&c),
    );
    c.tick(1.0);
    runner.ok("Wake sin transición colgada", !c.transition_active(), "");

    // Portátil apagado: NoLaptop, reintento y ayuda.
    let mut c = core(DemoMode::LaptopOff, queue);
    c.debug_set_screen(Screen::Home {
        tab: Tab::Portable,
        selected: 0,
    });
    press(&mut c, Input::A);
    runner.ok(
        "portátil apagado -> NoLaptop",
        matches!(
            c.screen(),
            Screen::NoLaptop {
                game_id: 7,
                tried: false,
                ..
            }
        ),
        screen_id(&c),
    );
    press(&mut c, Input::A);
    runner.ok(
        "reintento marca tried",
        matches!(c.screen(), Screen::NoLaptop { tried: true, .. }),
        screen_id(&c),
    );
    press(&mut c, Input::Y);
    runner.ok(
        "Y pide ayuda",
        matches!(
            c.screen(),
            Screen::NoLaptop {
                help_sent: true,
                ..
            }
        ),
        screen_id(&c),
    );
    press(&mut c, Input::B);
    runner.ok(
        "B vuelve al menú",
        matches!(c.screen(), Screen::Home { .. }),
        screen_id(&c),
    );

    // Fallo genérico -> Error -> aviso enviado.
    let mut c = core(DemoMode::Failure, queue);
    press(&mut c, Input::A);
    runner.ok(
        "fallo -> Error",
        matches!(
            c.screen(),
            Screen::Error {
                kind: ErrorKind::EmulatorUnavailable,
                ..
            }
        ),
        screen_id(&c),
    );
    press(&mut c, Input::A);
    runner.ok(
        "A envía aviso",
        matches!(
            c.screen(),
            Screen::Error {
                sent: true,
                queued: false,
                ..
            }
        ),
        screen_id(&c),
    );
    press(&mut c, Input::B);
    runner.ok(
        "B tras aviso vuelve al menú",
        matches!(c.screen(), Screen::Home { .. }),
        screen_id(&c),
    );

    // PC offline -> cola local con JSON.
    let offline_queue = queue.join("offline");
    let mut c = core(DemoMode::Offline, &offline_queue);
    c.debug_set_screen(Screen::Error {
        game_id: 7,
        kind: ErrorKind::LaptopUnreachable,
        message: "El portátil no respondió.".to_string(),
        sent: false,
        queued: false,
    });
    press(&mut c, Input::A);
    let queued_json = json_files(&offline_queue).len();
    runner.ok(
        "PC offline -> aviso en cola local",
        matches!(
            c.screen(),
            Screen::Error {
                sent: false,
                queued: true,
                ..
            }
        ) && queued_json == 1,
        format!("{}: {} JSON", screen_id(&c), queued_json),
    );
    if let Some(path) = json_files(&offline_queue).first() {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        runner.ok(
            "cola JSON contiene juego/kind",
            text.contains("\"game_id\": 7") && text.contains("laptop_unreachable"),
            &text,
        );
    } else {
        runner.ok("cola JSON legible", false, "no se encontró archivo");
    }

    // Apagado anidado con confirmación.
    let mut c = core(DemoMode::Ok, queue);
    press(&mut c, Input::Menu);
    runner.ok(
        "MENÚ abre menú",
        matches!(c.screen(), Screen::Menu { selected: 0, .. }),
        screen_id(&c),
    );
    press(&mut c, Input::A);
    runner.ok(
        "Apagar pide confirmación",
        matches!(
            c.screen(),
            Screen::ShutdownConfirm {
                confirmed: false,
                ..
            }
        ),
        screen_id(&c),
    );
    press(&mut c, Input::A);
    runner.ok(
        "A confirma apagado",
        c.power_off
            && !c.running
            && matches!(
                c.screen(),
                Screen::ShutdownConfirm {
                    confirmed: true,
                    ..
                }
            ),
        screen_id(&c),
    );
    runner.ok(
        "se ejecutó power shutdown",
        c.demo_calls()
            .map(|calls| calls.iter().any(|call| call == "power:shutdown"))
            .unwrap_or(false),
        format!("{:?}", c.demo_calls()),
    );

    // Batería baja -> pausa; cargador -> reanuda.
    let mut c = core(DemoMode::Ok, queue);
    c.set_power(PowerInfo::battery(8, false));
    runner.ok(
        "batería 8% -> Pause",
        matches!(c.screen(), Screen::Pause { battery_pct: 8, .. }),
        screen_id(&c),
    );
    c.set_power(PowerInfo::ac());
    runner.ok(
        "cargador -> reanuda menú",
        matches!(c.screen(), Screen::Home { .. }),
        screen_id(&c),
    );

    // Entrada: teclado, mando y genérico.
    use winit::keyboard::KeyCode;
    runner.ok(
        "teclado Z = A",
        InputMap::key(KeyCode::KeyZ) == Some(Input::A),
        format!("{:?}", InputMap::key(KeyCode::KeyZ)),
    );
    runner.ok(
        "teclado Escape = B",
        InputMap::key(KeyCode::Escape) == Some(Input::B),
        format!("{:?}", InputMap::key(KeyCode::Escape)),
    );
    runner.ok(
        "mando botón 0 = A",
        InputMap::gamepad_button(0) == Some(Input::A),
        format!("{:?}", InputMap::gamepad_button(0)),
    );
    runner.ok(
        "eje vertical negativo = arriba",
        InputMap::gamepad_axis(1, -0.8) == Some(Input::Up),
        format!("{:?}", InputMap::gamepad_axis(1, -0.8)),
    );
    let generic = InputMap::generic_gamepad();
    runner.ok(
        "mando genérico: abajo acepta",
        generic.accepts(Input::Down),
        "",
    );
    runner.ok(
        "mando genérico: derecha vuelve",
        generic.goes_back(Input::Right),
        "",
    );
    runner.ok(
        "teclado no acepta abajo",
        !InputMap::keyboard().accepts(Input::Down),
        "",
    );

    // Sanitización.
    let (clean, count) = sanitize_logs(
        "login password=hunter2 token: abc123 key=\"xyz\" ssid=MyNet psk=sec https://user:s3cret@example.com/a",
    );
    runner.ok(
        "sanitiza secretos y URLs",
        count >= 5
            && !clean.contains("hunter2")
            && !clean.contains("abc123")
            && !clean.contains("s3cret")
            && clean.contains("[redacted]"),
        format!("{clean} ({count})"),
    );

    // Render de todos los estados.
    let assets_root = match default_assets_root(None) {
        Ok(root) => root,
        Err(err) => {
            runner.ok("assets para render", false, err);
            return;
        }
    };
    let assets = match Assets::load(&assets_root, &library) {
        Ok(assets) => assets,
        Err(err) => {
            runner.ok("assets para render", false, err);
            return;
        }
    };
    runner.ok(
        "assets y fuentes cargadas",
        true,
        assets_root.display().to_string(),
    );

    let ctx = UiContext::new(true, "13:15", 0.0);
    let screens: Vec<(&str, Screen, Option<SaveInfo>)> = vec![
        (
            "home",
            Screen::Home {
                tab: Tab::All,
                selected: 0,
            },
            None,
        ),
        ("pair", Screen::Pair { step: 1 }, None),
        (
            "wake",
            Screen::Wake {
                game_id: 7,
                progress: 0.58,
                step: 2,
                cancelled: false,
            },
            None,
        ),
        (
            "play",
            Screen::Play { game_id: 3 },
            Some(SaveInfo {
                count: 2,
                last_label: Some("Manual 13:10".to_string()),
            }),
        ),
        (
            "error",
            Screen::Error {
                game_id: 7,
                kind: ErrorKind::LaptopUnreachable,
                message: "El portátil no respondió.".to_string(),
                sent: false,
                queued: false,
            },
            None,
        ),
        (
            "no-laptop",
            Screen::NoLaptop {
                game_id: 7,
                tried: true,
                help_sent: true,
                queued: false,
            },
            None,
        ),
        ("help", Screen::Help, None),
        ("menu", Screen::Menu { selected: 0 }, None),
        (
            "shutdown",
            Screen::ShutdownConfirm {
                confirmed: false,
                message: String::new(),
            },
            None,
        ),
        ("control", Screen::Control, None),
        (
            "pause",
            Screen::Pause {
                resume: Box::new(Screen::Home {
                    tab: Tab::All,
                    selected: 0,
                }),
                battery_pct: 8,
            },
            None,
        ),
    ];
    let mut all_rendered = true;
    let mut detail = String::new();
    for (name, screen, saves) in screens {
        let mut fb = Framebuffer::new(1280, 720);
        render_screen(&mut fb, &assets, &library, &screen, &ctx, saves.as_ref());
        let non_bg = fb
            .px
            .chunks(4)
            .filter(|p| !(p[0] == 35 && p[1] == 38 && p[2] == 46 && p[3] == 255))
            .count();
        if non_bg < 1000 {
            all_rendered = false;
            detail.push_str(&format!("{name}:{non_bg} "));
        }
    }
    runner.ok(
        "render de 11 estados",
        all_rendered,
        if detail.is_empty() {
            "todos con contenido"
        } else {
            detail.trim()
        },
    );

    // Exportación de frames.
    let export_dir = temp_dir("frames");
    match export_frames(&export_dir) {
        Ok(count) if count == 13 => {
            let pngs: Vec<PathBuf> = std::fs::read_dir(&export_dir)
                .map(|entries| {
                    entries
                        .filter_map(|entry| entry.ok())
                        .map(|entry| entry.path())
                        .filter(|path| path.extension().map(|ext| ext == "png").unwrap_or(false))
                        .collect()
                })
                .unwrap_or_default();
            let mut ok = pngs.len() == 13;
            let mut detail = if ok {
                "13 PNG 1280x720".to_string()
            } else {
                format!("hay {} PNG", pngs.len())
            };
            for path in &pngs {
                match image::open(path) {
                    Ok(img) if img.width() == 1280 && img.height() == 720 => {}
                    _ => {
                        ok = false;
                        detail.push_str(&format!(" {}:bad", path.display()));
                    }
                }
            }
            runner.ok("export 13 frames válidos", ok, detail);
        }
        other => runner.ok("export 13 frames válidos", false, format!("{other:?}")),
    }
}

pub fn run() -> Result<u8, String> {
    println!("emustream-menu selftest (núcleo + render + export)");
    let queue = temp_dir("queue");
    let mut runner = Runner::new();
    main_checks(&mut runner, &queue);
    runner.finish()
}
