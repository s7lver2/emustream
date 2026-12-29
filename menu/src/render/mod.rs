//! Renderizado sin ventana: framebuffer + fuentes + carátulas.
//!
//! `Renderer` (ver app) recoge un Framebuffer y lo presenta: softbuffer en el
//! escritorio y SDL2 en la Raspberry (documentado en docs/SDL2_BACKEND.md).

pub mod assets;
pub mod framebuffer;
pub mod text;
pub mod ui;

pub use assets::Assets;
pub use framebuffer::{Color, Framebuffer, Rect, HEIGHT, WIDTH};
pub use text::{Align, FontKind, FontSet, TextRenderer};
pub use ui::{render_screen, UiContext};
