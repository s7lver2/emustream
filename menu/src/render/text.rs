//! Tipografía con fontdue: Figtree para texto, Bungee para títulos/nombres.
//!
//! La rasterización se cachea por (fuente, carácter, tamaño) para no recalcular
//! glifos en cada fotograma. Texto en español con tildes y «ñ» funciona con
//! ambas fuentes (incluidas en assets/fonts).

use std::collections::HashMap;
use std::hash::Hash;
use std::path::Path;

use fontdue::{Font, FontSettings, Metrics};

use super::framebuffer::{Color, Framebuffer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontKind {
    Bungee,
    Figtree,
}

impl FontKind {
    pub fn index(self) -> u8 {
        match self {
            FontKind::Bungee => 0,
            FontKind::Figtree => 1,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FontSet {
    pub bungee: Font,
    pub figtree: Font,
}

impl FontSet {
    pub fn load(assets_root: &Path) -> Result<Self, String> {
        let fonts = assets_root.join("fonts");
        let bungee_path = fonts.join("Bungee-Regular.ttf");
        let figtree_path = fonts.join("Figtree-Variable.ttf");

        let figtree_bytes = std::fs::read(&figtree_path)
            .map_err(|e| format!("No pude leer {}: {e}", figtree_path.display()))?;
        let figtree = Font::from_bytes(figtree_bytes, FontSettings::default())
            .map_err(|e| format!("Fuente Figtree inválida: {e}"))?;

        let bungee = match std::fs::read(&bungee_path) {
            Ok(bytes) => Font::from_bytes(bytes, FontSettings::default())
                .map_err(|e| format!("Fuente Bungee inválida: {e}"))?,
            Err(_) => figtree.clone(),
        };

        Ok(Self { bungee, figtree })
    }

    pub fn font(&self, kind: FontKind) -> &Font {
        match kind {
            FontKind::Bungee => &self.bungee,
            FontKind::Figtree => &self.figtree,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone)]
struct GlyphKey {
    kind: FontKind,
    ch: char,
    px: u16,
}

impl PartialEq for GlyphKey {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.ch == other.ch && self.px == other.px
    }
}
impl Eq for GlyphKey {}
impl Hash for GlyphKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.kind.index().hash(state);
        self.ch.hash(state);
        self.px.hash(state);
    }
}

pub struct TextRenderer<'a> {
    fb: &'a mut Framebuffer,
    fonts: &'a FontSet,
    cache: HashMap<GlyphKey, (Metrics, Vec<u8>)>,
}

impl<'a> TextRenderer<'a> {
    pub fn new(fb: &'a mut Framebuffer, fonts: &'a FontSet) -> Self {
        Self {
            fb,
            fonts,
            cache: HashMap::new(),
        }
    }

    fn glyph(&mut self, kind: FontKind, ch: char, px: f32) -> (Metrics, Vec<u8>) {
        let px_i = px.round().clamp(6.0, 256.0) as u16;
        let key = GlyphKey { kind, ch, px: px_i };
        if let Some(glyph) = self.cache.get(&key) {
            return glyph.clone();
        }
        let font = self.fonts.font(kind);
        let (metrics, bitmap) = font.rasterize(ch, px);
        self.cache.insert(key.clone(), (metrics, bitmap));
        self.cache.get(&key).unwrap().clone()
    }

    pub fn text_width(&self, text: &str, kind: FontKind, px: f32) -> f32 {
        let px_i = px.round().clamp(6.0, 256.0) as f32;
        let font = self.fonts.font(kind);
        text.chars()
            .map(|ch| font.rasterize(ch, px_i).0.advance_width)
            .sum()
    }

    pub fn draw_top(
        &mut self,
        text: &str,
        x: f32,
        top: f32,
        px: f32,
        color: Color,
        kind: FontKind,
        align: Align,
    ) {
        let width = self.text_width(text, kind, px);
        let start_x = match align {
            Align::Left => x,
            Align::Center => x - width / 2.0,
            Align::Right => x - width,
        };
        let font = self.fonts.font(kind);
        let ascent = font.rasterize('A', px).0.ymin as f32;
        let baseline = top - ascent;
        self.draw_baseline(text, start_x, baseline, px, color, kind);
    }

    pub fn draw_baseline(
        &mut self,
        text: &str,
        x: f32,
        baseline: f32,
        px: f32,
        color: Color,
        kind: FontKind,
    ) {
        let mut cx = x;
        for ch in text.chars() {
            let (metrics, bitmap) = self.glyph(kind, ch, px);
            let dx = cx + metrics.xmin as f32;
            let dy = baseline + metrics.ymin as f32;
            self.blit_glyph(&bitmap, metrics.width, metrics.height, dx, dy, color);
            cx += metrics.advance_width;
        }
    }

    fn blit_glyph(
        &mut self,
        bitmap: &[u8],
        width: usize,
        height: usize,
        x: f32,
        y: f32,
        color: Color,
    ) {
        if width == 0 || height == 0 {
            return;
        }
        let start_x = x.floor() as i32;
        let start_y = y.floor() as i32;
        for row in 0..height {
            for col in 0..width {
                let coverage = bitmap[row * width + col];
                if coverage == 0 {
                    continue;
                }
                let alpha = ((coverage as u32 * color.a as u32) / 255) as u8;
                if alpha == 0 {
                    continue;
                }
                self.fb.blend_pixel(
                    start_x + col as i32,
                    start_y + row as i32,
                    Color {
                        r: color.r,
                        g: color.g,
                        b: color.b,
                        a: alpha,
                    },
                );
            }
        }
    }

    pub fn fb_mut(&mut self) -> &mut Framebuffer {
        self.fb
    }

    pub fn wrap(&self, text: &str, max_width: f32, kind: FontKind, px: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        for word in text.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if self.text_width(&candidate, kind, px) <= max_width || line.is_empty() {
                line = candidate;
                if self.text_width(&line, kind, px) > max_width {
                    // Palabra muy larga: partir por caracteres.
                    while self.text_width(&line, kind, px) > max_width && line.len() > 1 {
                        line.pop();
                    }
                    if !line.is_empty() {
                        lines.push(line.clone());
                        line = word.chars().skip(line.chars().count()).collect();
                    }
                }
            } else {
                lines.push(line.clone());
                line = word.to_string();
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        lines
    }

    pub fn truncate(&self, text: &str, max_width: f32, kind: FontKind, px: f32) -> String {
        if self.text_width(text, kind, px) <= max_width {
            return text.to_string();
        }
        let ell = "…";
        let mut out = String::new();
        for ch in text.chars() {
            let candidate = format!("{out}{ch}");
            if self.text_width(&candidate, kind, px) + self.text_width(ell, kind, px) > max_width {
                out.push_str(ell);
                return out;
            }
            out.push(ch);
        }
        out
    }
}
