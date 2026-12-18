pub mod commands;
pub mod dmx;
pub mod engine;
pub mod model;

use engine::EngineHandle;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let engine = EngineHandle::start();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            #[cfg(desktop)]
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;
            Ok(())
        })
        .manage(engine)
        .invoke_handler(tauri::generate_handler![
            commands::get_engine_snapshot,
            commands::get_dmx_frame,
            commands::set_blackout,
            commands::set_mega_blackout,
            commands::set_grand_master,
            commands::set_bpm,
            commands::set_mib_config,
            commands::set_stage_config,
            commands::set_fixture_base_state,
            commands::set_fixture_override,
            commands::clear_fixture_override,
            commands::upsert_effect,
            commands::delete_effect,
            commands::upsert_show_phase,
            commands::delete_show_phase,
            commands::set_active_phase,
            commands::set_manual_pauses_effects,
            commands::set_live_performance,
            commands::apply_group_state,
            commands::upsert_patch_entry,
            commands::remove_patch_entry,
            commands::upsert_fixture_profile,
            commands::reset_fixture_profile,
            commands::import_ofl_fixture,
            commands::set_output_config,
            commands::list_serial_ports,
            commands::set_dmx_test,
            commands::save_project,
            commands::load_project,
            commands::reset_default_project,
            commands::list_projects,
            commands::create_project,
            commands::rename_project,
            commands::delete_project,
            commands::export_project_json,
            commands::import_project_json,
            commands::export_project_file,
            commands::export_backup,
            commands::import_backup,
            commands::open_data_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
