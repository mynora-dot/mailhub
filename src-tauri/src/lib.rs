mod ai;
pub mod autoconfig;
pub mod commands;
mod core;
mod db;
mod error;
mod imap;
pub mod model;
mod oauth;
mod parse;
mod proxy;
mod smtp;
mod store;
mod sync;

use std::sync::Arc;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let core = Arc::new(core::Core::new(db::Database::open(
                &dir.join("mailhub.sqlite3"),
            )?));
            app.manage(core.clone());
            tauri::async_runtime::spawn(sync::background(app.handle().clone(), core));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::health_check,
            commands::list_provider_presets,
            commands::detect_provider,
            commands::test_account_connection,
            commands::add_account,
            commands::list_accounts,
            commands::reauth_account,
            commands::update_account,
            commands::remove_account,
            commands::get_proxy_url,
            commands::set_proxy_url,
            commands::set_account_proxy,
            commands::list_folders,
            commands::list_messages,
            commands::search_emails,
            commands::sync_account,
            commands::sync_all_accounts,
            commands::fetch_message_body,
            commands::get_message_headers,
            commands::preview_remote_images,
            commands::download_attachment,
            commands::mark_read,
            commands::mark_messages_read,
            commands::toggle_star,
            commands::move_message,
            commands::snooze_message,
            commands::save_draft,
            commands::get_draft,
            commands::delete_draft,
            commands::send_mail,
            commands::get_ai_config,
            commands::save_ai_config,
            commands::ai_summarize,
            commands::ai_translate,
            commands::ai_draft_reply,
            commands::ai_polish,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MailHub Tauri application");
}
