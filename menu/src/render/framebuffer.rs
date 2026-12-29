//! Framebuffer RGBA8 y dibujo básico (sin dependencias gráficas).
//!
//! La ventana usa softbuffer (`u32` 0x00RRGGBB); este framebuffer se convierte
//! por byte a ese formato al presentar. Permitir renderizar sin ventana es la
//! clave para `--selftest` y para exportar carátulas/estados a PNG.

pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 720;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn hex(rgb: u32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xff) as u8,
            g: ((rgb >> 8) & 0xff) as u8,
            b: (rgb & 0xff) as u8,
            a: 255,
        }
    }

    pub const WHITE: Self = Self::rgb(245, 246, 250);
    pub const BLACK: Self = Self::rgb(16, 17, 21);
    pub const DIM: Self = Self::rgb(164, 169, 182);
    pub const MUTED: Self = Self::rgb(122, 128, 145);
    pub const BG: Self = Self::hex(0x23262e);
    pub const BAR: Self = Self::hex(0x0e1014);
    pub const SELECTED: Self = Self::hex(0x3d424e);
    pub const ACCENT: Self = Self::hex(0x7cc6ff);
    pub const GOOD: Self = Self::hex(0x7ee0a8);
    pub const WARN: Self = Self::hex(0xffc86b);
    pub const BAD: Self = Self::hex(0xff7b7b);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

const fn clamp_i32(value: i32, min: i32, max: i32) -> i32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    pub const fn left(self) -> i32 {
        self.x
    }

    pub const fn top(self) -> i32 {
        self.y
    }

    pub const fn right(self) -> i32 {
        self.x + self.w as i32
    }

    pub const fn bottom(self) -> i32 {
        self.y + self.h as i32
    }

    pub const fn inset(self, n: i32) -> Rect {
        Rect::new(
            self.x + n,
            self.y + n,
            clamp_i32(self.w as i32 - 2 * n, 0, i32::MAX) as u32,
            clamp_i32(self.h as i32 - 2 * n, 0, i32::MAX) as u32,
        )
    }

    pub const fn contains_point(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w as i32 && y >= self.y && y < self.y + self.h as i32
    }
}

pub struct Framebuffer {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Framebuffer {
    pub fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            px: vec![0; (w as usize) * (h as usize) * 4],
        }
    }

    pub fn clear(&mut self, color: Color) {
        for chunk in self.px.chunks_exact_mut(4) {
            chunk.copy_from_slice(&[color.r, color.g, color.b, color.a]);
        }
    }

    fn inside(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as u32) < self.w && (y as u32) < self.h
    }

    fn idx(&self, x: i32, y: i32) -> usize {
        ((y as usize) * self.w as usize + x as usize) * 4
    }

    pub fn blend_pixel(&mut self, x: i32, y: i32, color: Color) {
        if !self.inside(x, y) || color.a == 0 {
            return;
        }
        let i = self.idx(x, y);
        let sa = color.a as u32;
        let da = self.px[i + 3] as u32;
        if sa == 255 {
            self.px[i] = color.r;
            self.px[i + 1] = color.g;
            self.px[i + 2] = color.b;
            self.px[i + 3] = 255;
            return;
        }
        let out_a = sa + da * (255 - sa) / 255;
        if out_a == 0 {
            return;
        }
        let blend = |s: u32, d: u32| -> u8 { ((s * sa + d * da * (255 - sa) / 255) / out_a) as u8 };
        self.px[i] = blend(color.r as u32, self.px[i] as u32);
        self.px[i + 1] = blend(color.g as u32, self.px[i + 1] as u32);
        self.px[i + 2] = blend(color.b as u32, self.px[i + 2] as u32);
        self.px[i + 3] = out_a as u8;
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        let x0 = rect.x.max(0);
        let y0 = rect.y.max(0);
        let x1 = (rect.right()).min(self.w as i32);
        let y1 = (rect.bottom()).min(self.h as i32);
        for y in y0..y1 {
            let row = self.idx(x0, y);
            let row_len = (x1 - x0) as usize * 4;
            self.px[row..row + row_len].fill(color.r as u8);
            // fill parcial por canal (más rápido y simple que un bucle)
            for i in 0..(x1 - x0) as usize {
                let p = row + i * 4;
                self.px[p] = color.r;
                self.px[p + 1] = color.g;
                self.px[p + 2] = color.b;
                self.px[p + 3] = color.a;
            }
        }
    }

    pub fn fill_rect_round(&mut self, rect: Rect, radius: i32, color: Color) {
        if rect.w == 0 || rect.h == 0 {
            return;
        }
        let r = radius.clamp(0, (rect.w.min(rect.h) / 2) as i32);
        for y in rect.top()..rect.bottom() {
            for x in rect.left()..rect.right() {
                if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
                    continue;
                }
                let dx = if x < rect.left() + r {
                    (rect.left() + r - x) as f32
                } else if x > rect.right() - r - 1 {
                    (x - (rect.right() - r - 1)) as f32
                } else {
                    0.0
                };
                let dy = if y < rect.top() + r {
                    (rect.top() + r - y) as f32
                } else if y > rect.bottom() - r - 1 {
                    (y - (rect.bottom() - r - 1)) as f32
                } else {
                    0.0
                };
                let dx = dx.max(0.0) * dx.max(0.0);
                let dy = dy.max(0.0) * dy.max(0.0);
                let inside = dx + dy <= (r as f32) * (r as f32);
                if inside {
                    self.blend_pixel(x, y, color);
                }
            }
        }
    }

    pub fn stroke_rect(&mut self, rect: Rect, thickness: u32, color: Color) {
        if rect.w == 0 || rect.h == 0 || thickness == 0 {
            return;
        }
        self.fill_rect(Rect::new(rect.x, rect.y, rect.w, thickness), color);
        self.fill_rect(
            Rect::new(rect.x, rect.bottom() - thickness as i32, rect.w, thickness),
            color,
        );
        self.fill_rect(Rect::new(rect.x, rect.y, thickness, rect.h), color);
        self.fill_rect(
            Rect::new(rect.right() - thickness as i32, rect.y, thickness, rect.h),
            color,
        );
    }

    pub fn fill_polygon(&mut self, points: &[(i32, i32)], color: Color) {
        if points.len() < 3 {
            return;
        }
        let min_x = points.iter().map(|p| p.0).min().unwrap().max(0);
        let max_x = points
            .iter()
            .map(|p| p.0)
            .max()
            .unwrap()
            .min(self.w as i32 - 1);
        let min_y = points.iter().map(|p| p.1).min().unwrap().max(0);
        let max_y = points
            .iter()
            .map(|p| p.1)
            .max()
            .unwrap()
            .min(self.h as i32 - 1);
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                if point_in_polygon(x, y, points) {
                    self.blend_pixel(x, y, color);
                }
            }
        }
    }

    /// Blit de una imagen RGBA8 sin escalar (coordenadas a píxeles).
    pub fn fill_circle(&mut self, cx: i32, cy: i32, radius: i32, color: Color) {
        if radius <= 0 {
            return;
        }
        let r2 = radius * radius;
        for y in (cy - radius)..(cy + radius + 1) {
            for x in (cx - radius)..(cx + radius + 1) {
                let dx = x - cx;
                let dy = y - cy;
                if dx * dx + dy * dy <= r2 {
                    self.blend_pixel(x, y, color);
                }
            }
        }
    }

    pub fn blit(&mut self, src: &[u8], sw: u32, sh: u32, dx: i32, dy: i32) {
        self.blit_scaled(src, sw, sh, dx, dy, sw, sh);
    }

    /// Blit con escalado bilineal recortado al framebuffer.
    pub fn blit_scaled(
        &mut self,
        src: &[u8],
        sw: u32,
        sh: u32,
        dx: i32,
        dy: i32,
        dw: u32,
        dh: u32,
    ) {
        if dw == 0 || dh == 0 || sw == 0 || sh == 0 || src.len() < (sw * sh * 4) as usize {
            return;
        }
        let x0 = (dx.max(0)) as i32;
        let y0 = (dy.max(0)) as i32;
        let x1 = (dx + dw as i32).min(self.w as i32);
        let y1 = (dy + dh as i32).min(self.h as i32);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let scale_x = sw as f32 / dw as f32;
        let scale_y = sh as f32 / dh as f32;
        for y in y0..y1 {
            let sy_f = (y - dy) as f32 * scale_y;
            let sy0 = sy_f.floor() as i32;
            let sy1 = (sy0 + 1).min(sh as i32 - 1);
            let fy = sy_f - sy_f.floor();
            for x in x0..x1 {
                let sx_f = (x - dx) as f32 * scale_x;
                let sx0 = sx_f.floor() as i32;
                let sx1 = (sx0 + 1).min(sw as i32 - 1);
                let fx = sx_f - sx_f.floor();

                let sample = |sx: i32, sy: i32| -> [f32; 4] {
                    let i = ((sy as usize) * sw as usize + sx as usize) * 4;
                    [
                        src[i] as f32,
                        src[i + 1] as f32,
                        src[i + 2] as f32,
                        src[i + 3] as f32,
                    ]
                };
                let c00 = sample(sx0, sy0);
                let c10 = sample(sx1, sy0);
                let c01 = sample(sx0, sy1);
                let c11 = sample(sx1, sy1);
                let mut rgba = [0f32; 4];
                for c in 0..4 {
                    let top = c00[c] + (c10[c] - c00[c]) * fx;
                    let bottom = c01[c] + (c11[c] - c01[c]) * fx;
                    rgba[c] = top + (bottom - top) * fy;
                }
                let color = Color {
                    r: rgba[0].clamp(0.0, 255.0) as u8,
                    g: rgba[1].clamp(0.0, 255.0) as u8,
                    b: rgba[2].clamp(0.0, 255.0) as u8,
                    a: rgba[3].clamp(0.0, 255.0) as u8,
                };
                self.blend_pixel(x, y, color);
            }
        }
    }
}

fn point_in_polygon(x: i32, y: i32, points: &[(i32, i32)]) -> bool {
    let mut inside = false;
    let mut j = points.len() - 1;
    for i in 0..points.len() {
        let xi = points[i].0;
        let yi = points[i].1;
        let xj = points[j].0;
        let yj = points[j].1;
        if ((yi > y) != (yj > y))
            && (x as i64) < ((xj - xi) as i64) * ((y - yi) as i64) / ((yj - yi) as i64) + xi as i64
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}
