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
mod rules;
mod smtp;
mod store;
mod sync;
#[cfg(desktop)]
mod tray;

use std::sync::Arc;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_opener::init());
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_notification::init())
        .on_window_event(tray::window_event);
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_deep_link::init());
    builder
        .setup(|app| {
            let dir = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let core = Arc::new(core::Core::new(
                db::Database::open(&dir.join("mailhub.sqlite3"))?,
                store::Vault::open(&dir)?,
            ));
            app.manage(core.clone());
            #[cfg(desktop)]
            {
                if let Err(error) = tray::install(app, core.clone()) {
                    eprintln!("无法初始化系统托盘：{error}");
                }
                tauri::async_runtime::spawn(sync::background(app.handle().clone(), core));
            }
            #[cfg(mobile)]
            oauth::install_mobile_callback(app);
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
            commands::list_messages_paged,
            commands::search_emails,
            commands::search_emails_paged,
            commands::get_sidebar_counts,
            commands::list_rules,
            commands::save_rule,
            commands::delete_rule,
            commands::apply_rules_now,
            commands::get_app_preferences,
            commands::save_app_preferences,
            commands::sync_account,
            commands::sync_all_accounts,
            #[cfg(mobile)]
            commands::complete_mobile_oauth,
            #[cfg(mobile)]
            commands::sync_mobile_incremental,
            #[cfg(mobile)]
            commands::cancel_mobile_sync,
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
