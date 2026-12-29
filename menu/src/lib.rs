//! emustream menu: menú de consola para Raspberry Pi (winit/softbuffer en
//! escritorio; backend SDL2 documentado para la Pi).
//!
//! El núcleo (`core`) no necesita ventana; `render` produce framebuffers; `app`
//! une todo (ventana, exportación de frames y selftest).

#![allow(unused_crate_dependencies)]

pub mod app;
pub mod core;
pub mod emulator;
pub mod render;
