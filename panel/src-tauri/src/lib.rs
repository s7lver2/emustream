//! Backend del panel de administración emustream (Tauri 2, Windows).
//!
//! La frontera es el binario `emustreamctl` de la Raspberry Pi, invocado por SSH:
//!     ssh emustream@pi emustreamctl <subcomando> --json
//! Sin hardware accesible (o con EMUSTREAM_MOCK=1) se usa un backend mock
//! persistente en `panel/data`, siempre marcado como DEMO en las respuestas.

use tauri::Manager;

pub mod backend;
pub mod mock;
pub mod model;
pub mod ssh;

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = backend::resolve_data_dir(app.handle())?;
            let config = backend::load_config(&data_dir);
            let state = backend::AppState::new(data_dir, config)?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            backend::cmd_status,
            backend::cmd_games_list,
            backend::cmd_game_add,
            backend::cmd_game_remove,
            backend::cmd_alerts_list,
            backend::cmd_alert_resolve,
            backend::cmd_laptop_wake,
            backend::cmd_open_ssh_terminal,
            backend::cmd_take_control,
            backend::cmd_pair_status,
            backend::cmd_pair_generate,
            backend::cmd_pair_approve,
            backend::cmd_ui_state_get,
            backend::cmd_ui_state_set,
            backend::cmd_reconnect,
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar el panel de emustream");
}