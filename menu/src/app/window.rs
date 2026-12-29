//! Ventana winit + softbuffer (escritorio). El backend SDL2 de la Pi está
//! documentado en docs/SDL2_BACKEND.md y reutiliza el mismo `render_screen`.

use crate::app::{default_assets_root, Cli};
use crate::core::engine::AppCore;
use crate::core::game::Library;
use crate::render::assets::Assets;
use crate::render::framebuffer::Framebuffer;
use crate::render::ui::{render_screen, UiContext};

pub fn run(cli: Cli) -> Result<u8, String> {
    let library = Library::embedded()?;
    let assets_root = default_assets_root(cli.assets.as_deref())?;
    let assets = Assets::load(&assets_root, &library)?;
    let queue_dir = cli
        .queue_dir
        .clone()
        .unwrap_or_else(|| std::env::temp_dir().join("emustream-queue"));
    let backend = if let Some(ctl) = cli.ctl.clone() {
        crate::emulator::Backend::real(ctl)
    } else {
        crate::emulator::Backend::demo(cli.demo)
    };
    let core = AppCore::new(library, backend, queue_dir);
    let _ = core;
    let _ = assets;
    let _ = Framebuffer::new(64, 64);
    let _ = UiContext::new(true, "13:15", 0.0);
    let _ = render_screen
        as fn(
            &mut Framebuffer,
            &Assets,
            &Library,
            &crate::core::state::Screen,
            &UiContext,
            Option<&crate::emulator::SaveInfo>,
        );
    Err("ventana aún no implementada".to_string())
}
