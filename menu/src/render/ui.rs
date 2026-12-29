//! Dibujo de las pantallas del menú (1280x720), fiel al mockup y al spec.
//!
//! Colores: fondo #23262e, barras #0e1014, pestaña activa #3d424e.
//! Tarjetas 176x236, separación 20x18, retícula 6x2.

use crate::core::game::{Game, Library, Tab};
use crate::core::state::{ErrorKind, Screen};

use super::assets::Assets;
use super::framebuffer::{Color, Framebuffer, Rect, HEIGHT, WIDTH};
use super::text::{Align, FontKind, TextRenderer};

const CARD_W: u32 = 176;
const CARD_H: u32 = 236;
const GAP_X: u32 = 20;
const GAP_Y: u32 = 18;
const GRID_X: i32 = 62;
const GRID_Y: i32 = 122;

#[derive(Debug, Clone)]
pub struct UiContext {
    pub paired: bool,
    pub battery: Option<u8>,
    pub charging: bool,
    pub clock: String,
    pub now: f32,
}

impl UiContext {
    pub fn new(paired: bool, clock: &str, now: f32) -> Self {
        Self {
            paired,
            battery: None,
            charging: false,
            clock: clock.to_string(),
            now,
        }
    }

    pub fn with_power(
        paired: bool,
        clock: &str,
        now: f32,
        battery: Option<u8>,
        charging: bool,
    ) -> Self {
        Self {
            paired,
            battery,
            charging,
            clock: clock.to_string(),
            now,
        }
    }
}

fn draw_center(
    tr: &mut TextRenderer,
    text: &str,
    cx: f32,
    top: f32,
    px: f32,
    color: Color,
    kind: FontKind,
) {
    tr.draw_top(text, cx, top, px, color, kind, Align::Center);
}

fn panel(tr: &mut TextRenderer, rect: Rect, radius: i32) {
    let fb = tr.fb_mut();
    fb.fill_rect_round(rect, radius, Color::rgb(28, 31, 40));
    fb.stroke_rect(rect, 1, Color::rgb(58, 63, 78));
}

fn keycap(tr: &mut TextRenderer, x: i32, y: i32, key: &str, label: &str) -> i32 {
    let fb = tr.fb_mut();
    fb.fill_rect_round(Rect::new(x, y, 34, 34), 8, Color::rgb(43, 47, 56));
    fb.stroke_rect(Rect::new(x, y, 34, 34), 1, Color::rgb(92, 98, 114));
    drop(fb);
    tr.draw_top(
        key,
        x as f32 + 17.0,
        y as f32 + 8.0,
        15.0,
        Color::WHITE,
        FontKind::Bungee,
        Align::Center,
    );
    let lw = tr.text_width(label, FontKind::Figtree, 17.0);
    tr.draw_top(
        label,
        x as f32 + 42.0,
        y as f32 + 7.0,
        17.0,
        Color::rgb(236, 238, 244),
        FontKind::Figtree,
        Align::Left,
    );
    42 + lw as i32
}

fn lock_icon(tr: &mut TextRenderer, x: i32, y: i32, size: i32, color: Color) {
    let fb = tr.fb_mut();
    let s = (size / 22).max(1);
    fb.fill_rect_round(
        Rect::new(x, y + 9 * s, (20 * s) as u32, (15 * s) as u32),
        4 * s,
        color,
    );
    fb.fill_rect(
        Rect::new(x + 5 * s, y, (11 * s) as u32, (11 * s) as u32),
        color,
    );
    fb.fill_rect(
        Rect::new(x + 3 * s, y + 12 * s, (3 * s) as u32, (7 * s) as u32),
        color,
    );
    fb.fill_rect(
        Rect::new(x + 15 * s, y + 12 * s, (3 * s) as u32, (7 * s) as u32),
        color,
    );
}

fn check_icon(tr: &mut TextRenderer, x: i32, y: i32, size: i32, color: Color) {
    let fb = tr.fb_mut();
    let s = (size / 18).max(1);
    fb.fill_rect(
        Rect::new(x, y + 9 * s, (13 * s) as u32, (4 * s) as u32),
        color,
    );
    fb.fill_rect(
        Rect::new(x + 10 * s, y + 4 * s, (4 * s) as u32, (16 * s) as u32),
        color,
    );
}

fn warning_icon(tr: &mut TextRenderer, cx: i32, cy: i32, size: i32, color: Color) {
    let fb = tr.fb_mut();
    let h = size;
    let w = (size * 2 / 3) as i32;
    let points = [
        (cx, cy - h / 2),
        (cx - w / 2, cy + h / 2),
        (cx + w / 2, cy + h / 2),
    ];
    fb.fill_polygon(&points, color);
    // Signo "!" simple: barra y punto.
    fb.fill_rect(
        Rect::new(cx - 2, cy - h / 5, 4, (h / 3) as u32),
        Color::rgb(24, 22, 20),
    );
    fb.fill_rect(Rect::new(cx - 3, cy + h / 4, 6, 5), Color::rgb(24, 22, 20));
}

fn battery_icon(
    tr: &mut TextRenderer,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    level: u8,
    charging: bool,
    color: Color,
) {
    let fb = tr.fb_mut();
    fb.stroke_rect(Rect::new(x, y, w as u32, h as u32), 2, color);
    fb.fill_rect(Rect::new(x + w + 3, y + h / 2 - 3, 4, 6), color);
    let fill_w = ((w - 8) as i32 * (level as i32 / 100)).max(0);
    if fill_w > 0 {
        fb.fill_rect(
            Rect::new(x + 4, y + 4, fill_w as u32, (h - 8) as u32),
            color,
        );
    }
    if charging {
        fb.fill_rect(
            Rect::new(x + w / 2 - 2, y + h / 2 - 6, 4, 12),
            Color::rgb(16, 18, 22),
        );
    }
}

fn progress_bar(tr: &mut TextRenderer, x: i32, y: i32, w: u32, h: u32, frac: f32, color: Color) {
    let fb = tr.fb_mut();
    fb.fill_rect_round(
        Rect::new(x, y, w as u32, h as u32),
        h as i32 / 2,
        Color::rgb(44, 48, 60),
    );
    let fill_w = ((w as f32 * frac.clamp(0.0, 1.0)).round() as u32).max(0);
    if fill_w > 0 {
        fb.fill_rect_round(
            Rect::new(x, y, fill_w as u32, h as u32),
            h as i32 / 2,
            color,
        );
    }
}

fn card_rect(slot: usize) -> Rect {
    let col = (slot % 6) as i32;
    let row = (slot / 6) as i32;
    Rect::new(
        GRID_X + col * (CARD_W as i32 + GAP_X as i32),
        GRID_Y + row * (CARD_H as i32 + GAP_Y as i32),
        CARD_W,
        CARD_H,
    )
}

fn draw_cover(tr: &mut TextRenderer, assets: &Assets, game: &Game, rect: Rect) {
    let fb = tr.fb_mut();
    match assets.cover(game.id) {
        Some(cover) => fb.blit_scaled(
            &cover.rgba,
            cover.w,
            cover.h,
            rect.x,
            rect.y,
            CARD_W,
            CARD_H,
        ),
        None => {
            fb.fill_rect_round(rect, 6, Color::rgb(38, 42, 54));
            let label = game.name.chars().take(2).collect::<String>().to_uppercase();
            drop(fb);
            draw_center(
                tr,
                &label,
                rect.x as f32 + CARD_W as f32 / 2.0,
                rect.y as f32 + CARD_H as f32 / 2.0 - 14.0,
                34.0,
                Color::rgb(150, 156, 174),
                FontKind::Bungee,
            );
            return;
        }
    }
    fb.stroke_rect(rect, 1, Color::hex(0x1b1d24));
}

fn draw_selected_card(tr: &mut TextRenderer, assets: &Assets, game: &Game, rect: Rect) {
    let fb = tr.fb_mut();
    let dw = (CARD_W as f32 * 1.04).round() as u32;
    let dh = (CARD_H as f32 * 1.04).round() as u32;
    let cx = rect.x + CARD_W as i32 / 2;
    let cy = rect.y + CARD_H as i32 / 2;
    // Sombra y escala 1.04.
    fb.fill_rect(
        Rect::new(cx - dw as i32 / 2 + 3, cy - dh as i32 / 2 + 5, dw, dh),
        Color::rgba(0, 0, 0, 150),
    );
    match assets.cover(game.id) {
        Some(cover) => fb.blit_scaled(
            &cover.rgba,
            cover.w,
            cover.h,
            cx - dw as i32 / 2,
            cy - dh as i32 / 2,
            dw,
            dh,
        ),
        None => fb.fill_rect_round(
            Rect::new(cx - dw as i32 / 2, cy - dh as i32 / 2, dw, dh),
            8,
            Color::rgb(38, 42, 54),
        ),
    }
    drop(fb);
    // Anillo blanco y etiqueta blanca inferior con el nombre.
    tr.fb_mut().stroke_rect(
        Rect::new(rect.x - 2, rect.y - 2, CARD_W + 4, CARD_H + 4),
        3,
        Color::WHITE,
    );
    let label_y = rect.y + CARD_H as i32 - 38;
    tr.fb_mut()
        .fill_rect_round(Rect::new(rect.x, label_y, CARD_W, 36), 10, Color::WHITE);
    draw_center(
        tr,
        &game.name,
        rect.x as f32 + CARD_W as f32 / 2.0,
        label_y as f32 + 9.0,
        17.0,
        Color::rgb(20, 21, 26),
        FontKind::Bungee,
    );
}

fn render_home(
    tr: &mut TextRenderer,
    assets: &Assets,
    library: &Library,
    screen: &Screen,
    ctx: &UiContext,
) {
    let (tab, selected) = match screen {
        Screen::Home { tab, selected } => (*tab, *selected),
        _ => return,
    };

    tr.fb_mut().clear(Color::BG);

    // Barra superior 48 px.
    tr.fb_mut()
        .fill_rect(Rect::new(0, 0, WIDTH, 48), Color::BAR);
    tr.draw_top(
        "emustream",
        24.0,
        11.0,
        23.0,
        Color::WHITE,
        FontKind::Bungee,
        Align::Left,
    );

    let mut x = WIDTH as f32 - 24.0;
    let clock_w = tr.text_width(&ctx.clock, FontKind::Bungee, 20.0);
    x -= clock_w;
    tr.draw_top(
        &ctx.clock,
        x,
        14.0,
        20.0,
        Color::rgb(222, 226, 236),
        FontKind::Bungee,
        Align::Right,
    );
    x -= 18.0;
    let pair_text = if ctx.paired {
        "Mando conectado"
    } else {
        "Sin mando"
    };
    let pair_w = tr.text_width(pair_text, FontKind::Figtree, 16.0);
    x -= pair_w;
    let pair_color = if ctx.paired {
        Color::rgb(190, 196, 210)
    } else {
        Color::WARN
    };
    tr.draw_top(
        pair_text,
        x,
        19.0,
        16.0,
        pair_color,
        FontKind::Figtree,
        Align::Right,
    );
    if let Some(battery) = ctx.battery {
        let label = format!("Batería {battery}%");
        let bw = tr.text_width(&label, FontKind::Figtree, 15.0);
        x -= bw + 16.0;
        let color = if battery <= 15 {
            Color::WARN
        } else {
            Color::rgb(190, 196, 210)
        };
        tr.draw_top(
            &label,
            x,
            20.0,
            15.0,
            color,
            FontKind::Figtree,
            Align::Right,
        );
    }

    // Fila de pestañas 64 px (L1 ... R1).
    tr.fb_mut()
        .fill_rect(Rect::new(0, 48, WIDTH, 64), Color::BAR);
    tr.draw_top(
        "L1",
        24.0,
        71.0,
        14.0,
        Color::rgb(120, 126, 142),
        FontKind::Figtree,
        Align::Left,
    );
    tr.draw_top(
        "R1",
        WIDTH as f32 - 24.0,
        71.0,
        14.0,
        Color::rgb(120, 126, 142),
        FontKind::Figtree,
        Align::Right,
    );

    let tabs = [Tab::All, Tab::Classics, Tab::Portable];
    let mut total_w = 0f32;
    for _tab_kind in &tabs {
        total_w += 168.0;
    }
    total_w += 16.0 * (tabs.len() - 1) as f32;
    let mut bx = (WIDTH as f32 - total_w) / 2.0;
    for tab_kind in tabs {
        let rect = Rect::new(bx as i32, 52, 168, 56);
        if tab_kind == tab {
            let fb = tr.fb_mut();
            fb.fill_rect_round(rect, 10, Color::SELECTED);
            drop(fb);
        }
        let color = if tab_kind == tab {
            Color::WHITE
        } else {
            Color::rgb(198, 203, 214)
        };
        draw_center(
            tr,
            tab_kind.label(),
            bx + 84.0,
            67.0,
            19.0,
            color,
            FontKind::Figtree,
        );
        bx += 168.0 + 16.0;
    }

    // Retícula 6x2.
    let indices = library.indices(tab);
    for (slot, &game_idx) in indices.iter().enumerate() {
        if slot == selected {
            continue;
        }
        let game = &library.games()[game_idx];
        draw_cover(tr, assets, game, card_rect(slot));
    }
    if let Some(&game_idx) = indices.get(selected) {
        let game = &library.games()[game_idx];
        draw_selected_card(tr, assets, game, card_rect(selected));
    }

    // Línea de detalle 38 px.
    tr.fb_mut()
        .fill_rect(Rect::new(0, 620, WIDTH, 38), Color::BAR);
    let game = indices.get(selected).map(|&i| &library.games()[i]);
    if let Some(game) = game {
        let name_w = tr.text_width(&game.name, FontKind::Bungee, 18.0);
        tr.draw_top(
            &game.name,
            62.0,
            628.0,
            18.0,
            Color::WHITE,
            FontKind::Bungee,
            Align::Left,
        );
        let mut x = 62.0 + name_w + 12.0;
        let system_color = Color::rgb(210, 214, 226);
        tr.draw_top(
            &game.system,
            x,
            631.0,
            16.0,
            system_color,
            FontKind::Figtree,
            Align::Left,
        );
        x += tr.text_width(&game.system, FontKind::Figtree, 16.0) + 8.0;
        tr.draw_top(
            "·",
            x,
            631.0,
            16.0,
            Color::rgb(120, 126, 142),
            FontKind::Figtree,
            Align::Left,
        );
        x += 12.0;
        let help = if game.is_laptop() {
            "Se juega desde el portátil, lo despertamos por ti"
        } else {
            "Pulsa A para jugar"
        };
        let max = WIDTH as f32 - x - 62.0;
        let help = tr.truncate(help, max, FontKind::Figtree, 16.0);
        tr.draw_top(
            &help,
            x,
            631.0,
            16.0,
            Color::rgb(184, 189, 202),
            FontKind::Figtree,
            Align::Left,
        );
    }

    // Barra inferior 60 px.
    tr.fb_mut()
        .fill_rect(Rect::new(0, 660, WIDTH, 60), Color::BAR);
    lock_icon(tr, 24, 678, 24, Color::rgb(200, 205, 218));
    tr.draw_top(
        "MENÚ",
        58.0,
        674.0,
        18.0,
        Color::WHITE,
        FontKind::Figtree,
        Align::Left,
    );

    // Controles a la derecha: X Mando nuevo · Y Ayuda · A Jugar.
    let mut right_x = WIDTH as f32 - 24.0;
    let buttons = [("X", "Mando nuevo"), ("Y", "Ayuda"), ("A", "Jugar")];
    let mut widths: Vec<i32> = Vec::new();
    for (_key, label) in buttons {
        widths.push(42 + tr.text_width(label, FontKind::Figtree, 17.0) as i32);
    }
    let gap = 24.0;
    let total: i32 = widths.iter().sum::<i32>() + (buttons.len() - 1) as i32 * gap as i32;
    right_x -= total as f32;
    for (i, (key, label)) in buttons.iter().enumerate() {
        let w = keycap(tr, right_x as i32, 674, key, label);
        let _ = w;
        right_x += widths[i] as f32 + gap;
    }
}

fn render_pair(tr: &mut TextRenderer, screen: &Screen) {
    let step = match screen {
        Screen::Pair { step } => *step,
        _ => return,
    };
    tr.fb_mut().clear(Color::BG);
    let panel_rect = Rect::new(280, 120, 720, 480);
    panel(tr, panel_rect, 20);

    draw_center(
        tr,
        "Conecta tu mando",
        640.0,
        158.0,
        38.0,
        Color::WHITE,
        FontKind::Bungee,
    );
    draw_center(
        tr,
        "El menú funciona sin teclas ni ratón.",
        640.0,
        210.0,
        18.0,
        Color::rgb(176, 182, 196),
        FontKind::Figtree,
    );

    // Tres pasos numerados.
    let steps = [
        (
            "1",
            "Enciende el mando",
            "Pulsa el botón de encendido. La luz debe parpadear.",
        ),
        (
            "2",
            "Mantén el emparejamiento",
            "Mantén el botón de emparejado hasta que la luz parpadee varias veces.",
        ),
        (
            "3",
            "Espera la luz fija",
            "Cuando la luz quede encendida y fija, el mando ya está conectado.",
        ),
    ];
    for (i, (num, title, body)) in steps.iter().enumerate() {
        let y = 268 + i as i32 * 76;
        let active = i as u8 == step;
        let fb = tr.fb_mut();
        if active {
            fb.fill_rect_round(Rect::new(340, y - 10, 600, 64), 12, Color::SELECTED);
        }
        drop(fb);
        let circle = Rect::new(372, y - 2, 44, 44);
        if active {
            tr.fb_mut()
                .fill_circle(circle.x + 22, circle.y + 22, 22, Color::ACCENT);
        } else {
            tr.fb_mut()
                .stroke_rect(circle, 2, Color::rgb(110, 116, 134));
        }
        draw_center(
            tr,
            num,
            circle.x as f32 + 22.0,
            y as f32 + 10.0,
            20.0,
            if active {
                Color::rgb(16, 20, 28)
            } else {
                Color::rgb(190, 195, 208)
            },
            FontKind::Bungee,
        );
        tr.draw_top(
            title,
            440.0,
            y as f32 + 2.0,
            22.0,
            if active {
                Color::WHITE
            } else {
                Color::rgb(214, 218, 228)
            },
            FontKind::Figtree,
            Align::Left,
        );
        tr.draw_top(
            body,
            440.0,
            y as f32 + 32.0,
            16.0,
            Color::rgb(166, 172, 188),
            FontKind::Figtree,
            Align::Left,
        );
    }

    // Pie de pantalla.
    let fb = tr.fb_mut();
    fb.fill_rect(Rect::new(340, 520, 600, 1), Color::rgb(52, 57, 72));
    drop(fb);
    if step >= 2 {
        draw_center(
            tr,
            "Mando conectado",
            640.0,
            478.0,
            20.0,
            Color::GOOD,
            FontKind::Figtree,
        );
    } else {
        draw_center(
            tr,
            "Pulsa A para continuar",
            640.0,
            482.0,
            18.0,
            Color::rgb(190, 195, 208),
            FontKind::Figtree,
        );
    }

    let w1 = keycap(tr, 360, 556, "B", "Volver");
    let w2 = keycap(
        tr,
        360 + w1 + 24,
        556,
        "A",
        if step >= 2 {
            "Ya está conectado"
        } else {
            "Continuar"
        },
    );
    let _ = w2;
}

fn render_wake(tr: &mut TextRenderer, library: &Library, screen: &Screen, ctx: &UiContext) {
    let (game_id, progress, step, cancelled) = match screen {
        Screen::Wake {
            game_id,
            progress,
            step,
            cancelled,
        } => (*game_id, *progress, *step, *cancelled),
        _ => return,
    };
    tr.fb_mut().clear(Color::BG);
    let panel_rect = Rect::new(260, 140, 760, 440);
    panel(tr, panel_rect, 20);

    let Some(game) = library.get(game_id) else {
        draw_center(
            tr,
            "Preparando Juego",
            640.0,
            200.0,
            34.0,
            Color::WHITE,
            FontKind::Bungee,
        );
        return;
    };

    draw_center(
        tr,
        "Preparando Juego",
        640.0,
        186.0,
        36.0,
        Color::WHITE,
        FontKind::Bungee,
    );
    draw_center(
        tr,
        &format!("· {}", game.name),
        640.0,
        236.0,
        22.0,
        Color::rgb(196, 202, 216),
        FontKind::Figtree,
    );
    draw_center(
        tr,
        "No tienes que hacer nada. Suele tardar menos de un minuto",
        640.0,
        274.0,
        18.0,
        Color::rgb(176, 182, 196),
        FontKind::Figtree,
    );

    let bar_w = 640u32;
    let bar_y = 330;
    progress_bar(
        tr,
        320,
        bar_y,
        bar_w,
        20,
        if cancelled { 0.0 } else { progress },
        Color::ACCENT,
    );

    draw_center(
        tr,
        &format!("{}", ((progress.clamp(0.0, 1.0)) * 100.0).round() as u32),
        300.0,
        358.0,
        20.0,
        Color::rgb(210, 216, 230),
        FontKind::Figtree,
    );
    draw_center(
        tr,
        "%",
        340.0,
        360.0,
        20.0,
        Color::rgb(170, 176, 192),
        FontKind::Figtree,
    );

    let step_text = match step {
        1 => "Paso 1 de 3: despertando el portátil",
        2 => "Paso 2 de 3: abriendo el juego",
        _ => "Paso 3 de 3: preparando la imagen",
    };
    draw_center(
        tr,
        step_text,
        640.0,
        404.0,
        22.0,
        Color::WHITE,
        FontKind::Figtree,
    );

    // Spinner de tres puntos.
    let t = ctx.now;
    for (i, offset) in [-34, 0, 34].iter().enumerate() {
        let phase = (t * 2.0 + i as f32 * 2.0).sin().clamp(0.15, 1.0);
        tr.fb_mut().fill_circle(
            640 + offset,
            446,
            6,
            Color::rgba(124, 198, 255, (120.0 + phase * 135.0) as u8),
        );
    }

    keycap(tr, 548, 520, "B", "Cancelar");
    if cancelled {
        draw_center(
            tr,
            "Cancelado",
            640.0,
            528.0,
            18.0,
            Color::WARN,
            FontKind::Figtree,
        );
    }
}

fn render_play(
    tr: &mut TextRenderer,
    library: &Library,
    screen: &Screen,
    saves: Option<&crate::emulator::SaveInfo>,
) {
    let game_id = match screen {
        Screen::Play { game_id } => *game_id,
        _ => return,
    };
    tr.fb_mut().clear(Color::BG);
    let panel_rect = Rect::new(260, 150, 760, 420);
    panel(tr, panel_rect, 20);

    let Some(game) = library.get(game_id) else {
        draw_center(
            tr,
            "Abriendo Juego",
            640.0,
            240.0,
            36.0,
            Color::WHITE,
            FontKind::Bungee,
        );
        return;
    };

    draw_center(
        tr,
        "Abriendo Juego",
        640.0,
        196.0,
        38.0,
        Color::WHITE,
        FontKind::Bungee,
    );
    draw_center(
        tr,
        &game.name,
        640.0,
        252.0,
        30.0,
        Color::rgb(226, 230, 240),
        FontKind::Bungee,
    );
    draw_center(
        tr,
        &format!("· {} · {}", game.system, game.emulator),
        640.0,
        296.0,
        17.0,
        Color::rgb(172, 178, 194),
        FontKind::Figtree,
    );

    let saves_text = match saves {
        Some(saves) if saves.count > 0 => format!(
            "Guardados automáticos: {} · última: {}",
            saves.count,
            saves.last_label.as_deref().unwrap_or("—")
        ),
        Some(_) => "Guardados automáticos activos (sin guardados todavía)".to_string(),
        None => "Guardados automáticos activos".to_string(),
    };
    draw_center(
        tr,
        &saves_text,
        640.0,
        344.0,
        18.0,
        Color::rgb(178, 184, 200),
        FontKind::Figtree,
    );

    draw_center(
        tr,
        "Para salir del juego, pulsa a la vez Select y Start",
        640.0,
        404.0,
        20.0,
        Color::WHITE,
        FontKind::Figtree,
    );
    keycap(tr, 548, 520, "B", "Volver");
}

fn render_error(tr: &mut TextRenderer, library: &Library, screen: &Screen) {
    let (game_id, kind, message, sent, queued) = match screen {
        Screen::Error {
            game_id,
            kind,
            message,
            sent,
            queued,
        } => (*game_id, *kind, message.clone(), *sent, *queued),
        _ => return,
    };
    tr.fb_mut().clear(Color::BG);
    let panel_rect = Rect::new(230, 110, 820, 500);
    panel(tr, panel_rect, 20);

    let title = match kind {
        ErrorKind::LaptopUnreachable => "No encuentro el portátil",
        _ => "¿Algo no va bien?",
    };
    draw_center(
        tr,
        title,
        640.0,
        156.0,
        36.0,
        Color::WHITE,
        FontKind::Bungee,
    );
    if let Some(game) = library.get(game_id) {
        draw_center(
            tr,
            &format!("Juego: {} · {}", game.name, game.system),
            640.0,
            206.0,
            20.0,
            Color::rgb(190, 196, 210),
            FontKind::Figtree,
        );
    }

    let wrap_width = 700.0;
    let lines = tr.wrap(&message, wrap_width, FontKind::Figtree, 22.0);
    let mut y = 252.0;
    for line in lines.iter().take(6) {
        draw_center(
            tr,
            line,
            640.0,
            y,
            22.0,
            Color::rgb(228, 232, 242),
            FontKind::Figtree,
        );
        y += 32.0;
    }

    let advice = kind.advice();
    let advice_lines = tr.wrap(advice, wrap_width, FontKind::Figtree, 17.0);
    let mut ay = 252.0 + lines.len().max(1) as f32 * 32.0 + 16.0;
    for line in advice_lines.iter().take(3) {
        draw_center(
            tr,
            line,
            640.0,
            ay,
            17.0,
            Color::rgb(168, 174, 190),
            FontKind::Figtree,
        );
        ay += 25.0;
    }

    let status = if sent {
        ("Aviso enviado. Pulsa B para volver.", Color::GOOD)
    } else if queued {
        (
            "Aviso guardado localmente. Se enviará cuando el PC esté disponible.",
            Color::WARN,
        )
    } else {
        ("", Color::WHITE)
    };
    if !status.0.is_empty() {
        draw_center(
            tr,
            status.0,
            640.0,
            508.0,
            19.0,
            status.1,
            FontKind::Figtree,
        );
        keycap(tr, 548, 556, "B", "Volver");
    } else {
        draw_center(
            tr,
            "Pulsa A para avisar a quien cuida de la consola",
            640.0,
            500.0,
            19.0,
            Color::rgb(214, 220, 232),
            FontKind::Figtree,
        );
        keycap(tr, 500, 556, "A", "Enviar aviso");
        keycap(tr, 548 + 240, 556, "B", "Volver");
    }
}

fn render_no_laptop(tr: &mut TextRenderer, library: &Library, screen: &Screen) {
    let (game_id, tried, help_sent, queued) = match screen {
        Screen::NoLaptop {
            game_id,
            tried,
            help_sent,
            queued,
        } => (*game_id, *tried, *help_sent, *queued),
        _ => return,
    };
    tr.fb_mut().clear(Color::BG);
    let panel_rect = Rect::new(210, 96, 860, 528);
    panel(tr, panel_rect, 20);

    draw_center(
        tr,
        "No encuentro el portátil",
        640.0,
        138.0,
        36.0,
        Color::WHITE,
        FontKind::Bungee,
    );
    if let Some(game) = library.get(game_id) {
        draw_center(
            tr,
            &format!("Al abrir {} ({})", game.name, game.system),
            640.0,
            188.0,
            19.0,
            Color::rgb(192, 198, 214),
            FontKind::Figtree,
        );
    }

    let checks = [
        "¿Tiene cargador?",
        "¿Está encendido?",
        "¿La tapa está abierta?",
    ];
    for (i, check) in checks.iter().enumerate() {
        let y = 240 + i as i32 * 64;
        let fb = tr.fb_mut();
        fb.fill_rect_round(Rect::new(320, y - 10, 640, 54), 12, Color::rgb(36, 40, 52));
        drop(fb);
        tr.fb_mut()
            .fill_circle(360, y + 17, 18, Color::rgb(52, 58, 74));
        check_icon(tr, 348, y + 8, 24, Color::rgb(150, 158, 176));
        tr.draw_top(
            check,
            410.0,
            y as f32 + 10.0,
            22.0,
            Color::rgb(228, 232, 242),
            FontKind::Figtree,
            Align::Left,
        );
    }

    let status = if help_sent {
        if queued {
            "Aviso guardado localmente para s7."
        } else {
            "Aviso enviado a s7."
        }
    } else if tried {
        "El reintento falló: el portátil sigue sin respuesta."
    } else {
        "Aún sin respuesta. Revisa el portátil y prueba otra vez."
    };
    let color = if help_sent || tried {
        Color::WARN
    } else {
        Color::rgb(190, 196, 210)
    };
    draw_center(tr, status, 640.0, 478.0, 20.0, color, FontKind::Figtree);

    let y = 540;
    let w1 = keycap(tr, 330, y, "Y", "Pedir ayuda");
    let w2 = keycap(tr, 330 + w1 + 24, y, "A", "Probar otra vez");
    let _ = w2;
    keycap(tr, 330 + w1 + 24 + 300, y, "B", "Volver al menú");
}

fn render_help(tr: &mut TextRenderer) {
    tr.fb_mut().clear(Color::BG);
    let panel_rect = Rect::new(190, 60, 900, 600);
    panel(tr, panel_rect, 20);
    draw_center(
        tr,
        "Ayuda",
        640.0,
        100.0,
        38.0,
        Color::WHITE,
        FontKind::Bungee,
    );

    let sections = [
        ("Cómo jugar", "Selecciona un juego con las flechas y pulsa A. Las consolas se abren en la Raspberry; los juegos del portátil se despiertan solos y luego se lanzan."),
        ("Salir del juego", "Pulsa a la vez Select y Start. Si el mando no lo soporta, vuelve al menú con B cuando la partida lo permita."),
        ("Guardados", "Los guardados son automáticos. Hay tres copias rotativas y el respaldo, si está configurado, va al PC de administración, nunca al portátil."),
        ("Batería y apagado", "Con poca batería el menú se pausa y pide conectar el cargador. Usa MENÚ > Apagar para apagar la consola con confirmación."),
        ("Mando", "X abre el emparejado. En un mando genérico, abajo acepta y derecha vuelve en los diálogos."),
        ("Fase 5", "El control en directo y el streaming están pendientes; la pantalla de control es solo un marcador de estado."),
    ];

    let mut y = 180.0;
    for (title, body) in sections {
        tr.draw_top(
            title,
            250.0,
            y,
            24.0,
            Color::ACCENT,
            FontKind::Figtree,
            Align::Left,
        );
        y += 34.0;
        for line in tr.wrap(body, 760.0, FontKind::Figtree, 19.0).iter().take(3) {
            tr.draw_top(
                line,
                250.0,
                y,
                19.0,
                Color::rgb(210, 214, 226),
                FontKind::Figtree,
                Align::Left,
            );
            y += 26.0;
        }
        y += 18.0;
    }

    keycap(tr, 520, 596, "B", "Volver");
}

fn render_control(tr: &mut TextRenderer, assets: &Assets, library: &Library) {
    tr.fb_mut().clear(Color::BG);
    let panel_rect = Rect::new(120, 60, 1040, 600);
    panel(tr, panel_rect, 20);
    draw_center(
        tr,
        "Control en directo · fase 5",
        640.0,
        110.0,
        36.0,
        Color::WHITE,
        FontKind::Bungee,
    );
    draw_center(
        tr,
        "Esta vista no está disponible en v1. El streaming y el control remoto llegan en fases 3-5.",
        640.0,
        164.0,
        20.0,
        Color::rgb(190, 196, 210),
        FontKind::Figtree,
    );

    // Grilla pequeña de carátulas para recordar la librería.
    let indices = library.indices(Tab::All);
    for (slot, &game_idx) in indices.iter().take(12).enumerate() {
        let col = (slot % 6) as i32;
        let row = (slot / 6) as i32;
        let rect = Rect::new(360 + col * 130, 240 + row * 160, 110, 148);
        let game = &library.games()[game_idx];
        if let Some(cover) = assets.cover(game.id) {
            tr.fb_mut().blit_scaled(
                &cover.rgba,
                cover.w,
                cover.h,
                rect.x,
                rect.y,
                rect.w,
                rect.h,
            );
        } else {
            tr.fb_mut().fill_rect_round(rect, 8, Color::rgb(40, 44, 58));
        }
        tr.fb_mut().stroke_rect(rect, 1, Color::rgb(60, 65, 82));
    }

    draw_center(
        tr,
        "B Volver",
        640.0,
        620.0,
        22.0,
        Color::rgb(210, 216, 230),
        FontKind::Figtree,
    );
    keycap(tr, 580, 596, "B", "Volver");
}

fn render_menu_overlay(tr: &mut TextRenderer, screen: &Screen) {
    let selected = match screen {
        Screen::Menu { selected } => *selected,
        _ => return,
    };
    let fb = tr.fb_mut();
    fb.fill_rect(Rect::new(0, 0, WIDTH, HEIGHT), Color::rgba(6, 7, 11, 190));
    drop(fb);

    let rect = Rect::new(360, 150, 560, 420);
    panel(tr, rect, 20);
    draw_center(
        tr,
        "Menú",
        640.0,
        188.0,
        34.0,
        Color::WHITE,
        FontKind::Bungee,
    );

    let items = ["Apagar", "Ayuda", "Control en directo (fase 5)", "Cerrar"];
    for (i, item) in items.iter().enumerate() {
        let y = 254 + i as i32 * 74;
        let row = Rect::new(410, y, 460, 56);
        if i == selected {
            let fb = tr.fb_mut();
            fb.fill_rect_round(row, 12, Color::SELECTED);
            drop(fb);
        }
        draw_center(
            tr,
            item,
            640.0,
            y as f32 + 15.0,
            22.0,
            if i == selected {
                Color::WHITE
            } else {
                Color::rgb(208, 213, 226)
            },
            FontKind::Figtree,
        );
    }

    draw_center(
        tr,
        "A Seleccionar  ·  B Volver",
        640.0,
        596.0,
        18.0,
        Color::rgb(170, 176, 192),
        FontKind::Figtree,
    );
}

fn render_shutdown(tr: &mut TextRenderer, screen: &Screen) {
    let (confirmed, message) = match screen {
        Screen::ShutdownConfirm { confirmed, message } => (*confirmed, message.as_str()),
        _ => return,
    };
    let fb = tr.fb_mut();
    fb.fill_rect(Rect::new(0, 0, WIDTH, HEIGHT), Color::rgba(6, 7, 11, 200));
    drop(fb);

    let rect = Rect::new(340, 190, 600, 340);
    panel(tr, rect, 20);
    if confirmed {
        draw_center(
            tr,
            "Apagando",
            640.0,
            268.0,
            40.0,
            Color::WHITE,
            FontKind::Bungee,
        );
        let t = 1.0;
        for i in 0..3 {
            tr.fb_mut().fill_circle(
                640 - 26 + i * 26,
                350,
                7,
                Color::rgba(124, 198, 255, (160.0 + (t + i as f32) * 80.0 % 95.0) as u8),
            );
        }
        draw_center(
            tr,
            "La consola se apagará en unos segundos.",
            640.0,
            392.0,
            20.0,
            Color::rgb(190, 196, 210),
            FontKind::Figtree,
        );
    } else {
        draw_center(
            tr,
            "¿Apagar la consola?",
            640.0,
            252.0,
            36.0,
            Color::WHITE,
            FontKind::Bungee,
        );
        draw_center(
            tr,
            "La partida se guardará y la consola se apagará. La tele se apagará por HDMI-CEC si está disponible.",
            640.0,
            310.0,
            20.0,
            Color::rgb(200, 206, 220),
            FontKind::Figtree,
        );
        if !message.is_empty() {
            draw_center(
                tr,
                message,
                640.0,
                380.0,
                18.0,
                Color::WARN,
                FontKind::Figtree,
            );
        }
        keycap(tr, 470, 440, "A", "Sí, apagar");
        keycap(tr, 710, 440, "B", "No, volver");
    }
}

fn render_pause(tr: &mut TextRenderer, screen: &Screen) {
    let (battery, resume) = match screen {
        Screen::Pause {
            battery_pct,
            resume,
        } => (*battery_pct, Some(&**resume)),
        _ => return,
    };
    let fb = tr.fb_mut();
    fb.fill_rect(Rect::new(0, 0, WIDTH, HEIGHT), Color::rgba(6, 7, 11, 190));
    drop(fb);

    let rect = Rect::new(340, 200, 600, 320);
    panel(tr, rect, 20);
    draw_center(
        tr,
        "Pausa",
        640.0,
        252.0,
        40.0,
        Color::WHITE,
        FontKind::Bungee,
    );
    draw_center(
        tr,
        &format!("Batería al {battery}%"),
        640.0,
        318.0,
        24.0,
        Color::WARN,
        FontKind::Figtree,
    );
    let _ = resume;
    draw_center(
        tr,
        "Conecta el cargador para continuar. El menú se reanuda solo.",
        640.0,
        362.0,
        20.0,
        Color::rgb(204, 210, 224),
        FontKind::Figtree,
    );
    keycap(tr, 558, 452, "B", "Seguir");
}

/// Dibuja la pantalla indicada. Es la función que usa el visor y `--export-frames`.
pub fn render_screen(
    fb: &mut Framebuffer,
    assets: &Assets,
    library: &Library,
    screen: &Screen,
    ctx: &UiContext,
    saves: Option<&crate::emulator::SaveInfo>,
) {
    let mut tr = TextRenderer::new(fb, &assets.fonts);
    match screen {
        Screen::Home { .. } => render_home(&mut tr, assets, library, screen, ctx),
        Screen::Pair { .. } => render_pair(&mut tr, screen),
        Screen::Wake { .. } => render_wake(&mut tr, library, screen, ctx),
        Screen::Play { .. } => render_play(&mut tr, library, screen, saves),
        Screen::Error { .. } => render_error(&mut tr, library, screen),
        Screen::NoLaptop { .. } => render_no_laptop(&mut tr, library, screen),
        Screen::Help => render_help(&mut tr),
        Screen::Control => render_control(&mut tr, assets, library),
        Screen::Menu { .. } => render_menu_overlay(&mut tr, screen),
        Screen::ShutdownConfirm { .. } => render_shutdown(&mut tr, screen),
        Screen::Pause { .. } => render_pause(&mut tr, screen),
    }
}
