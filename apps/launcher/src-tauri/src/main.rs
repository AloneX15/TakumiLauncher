// TakumiLauncher Desktop Application
// Tauri + Rust backend, Svelte frontend

#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod accounts;
mod commands;
mod content;
mod content_commands;
mod forge;
mod game_logs;
mod gpu_preference;
mod install;
mod launch;
mod login_page;
mod memory;
mod minecraft_skins;
mod modpack;
mod private_instances;
mod private_runtime;
mod session;
mod settings;
mod skin_image;
mod skin_library;
mod skins;
mod skins_mod;
mod state;
mod system_info;
mod tuning;
mod updates;
mod web_connection;

#[cfg(test)]
mod e2e;

#[cfg(test)]
mod bench;

use state::AppState;
use std::sync::Arc;
use tauri::Manager;
use tracing::info;

fn main() {
    telemetry::init_telemetry(tracing::Level::INFO);

    tauri::Builder::default()
        .setup(|app| {
            let root = app
                .path_resolver()
                .app_data_dir()
                .ok_or("no se pudo determinar el directorio de datos")?;
            info!(
                "TakumiLauncher v{} — datos en {}",
                app.package_info().version,
                root.display()
            );
            types::i18n::set(settings::Settings::load(&root).language.as_deref());
            let state = Arc::new(AppState::new(root)?);
            // Event files a crash left decrypted in a private instance.
            private_runtime::scrub_all(&state);
            app.manage(state);
            Ok(())
        })
        .on_window_event(|event| memory::on_window_event(event.window(), event.event()))
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::open_data_folder,
            commands::get_versions,
            commands::get_loader_versions,
            commands::list_instances,
            commands::create_instance,
            commands::update_instance,
            commands::delete_instance,
            commands::open_instance_folder,
            commands::list_accounts,
            commands::remove_account,
            commands::set_active_account,
            commands::start_microsoft_login,
            commands::start_microsoft_code_login,
            commands::cancel_microsoft_login,
            commands::get_settings,
            commands::save_settings,
            commands::set_language,
            commands::launch_instance,
            commands::stop_instance,
            commands::repair_instance,
            commands::running_instances,
            commands::get_logs,
            commands::get_system_profile,
            commands::get_auto_memory,
            commands::sync_private_instance,
            private_instances::list_private_instances,
            private_instances::private_instance_image,
            private_instances::join_private_instance,
            commands::restart_private_instance,
            session::get_session,
            session::takumi_login,
            session::takumi_logout,
            session::get_news,
            updates::check_launcher_update,
            updates::install_launcher_update,
            web_connection::check_web_connection,
            content_commands::search_content,
            content_commands::list_content,
            content_commands::install_content,
            content_commands::optimize_instance,
            content_commands::set_content_enabled,
            content_commands::remove_content,
            content_commands::check_content_updates,
            content_commands::update_content,
            content_commands::search_modpacks,
            content_commands::install_modpack,
            content_commands::import_modpack,
            content_commands::duplicate_instance,
            skins::get_skin,
            skins::save_skin,
            skins::read_skin_file,
            minecraft_skins::get_minecraft_skin,
            minecraft_skins::save_minecraft_skin,
            skin_library::list_saved_skins,
            skin_library::remove_saved_skin,
            skins_mod::takumi_skins_support,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
