use crate::{
    core::Core,
    db::Database,
    error::{Error, Result},
    sync,
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::Duration;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Manager, Window, WindowEvent,
};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::Notify;

const TRAY_ID: &str = "mailhub";
const MAIN_WINDOW: &str = "main";

#[derive(Default)]
struct NewMailBatch {
    count: usize,
    first_id: Option<i64>,
}

#[derive(Default)]
struct TrayState {
    new_mail: Mutex<NewMailBatch>,
    notifications: Notify,
    unread: Notify,
    syncing: AtomicBool,
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn tray_text(count: u64) -> String {
    format!("MailHub · {count} 封未读")
}

pub(crate) fn unread_text(db: &Database) -> Result<String> {
    db.unread_count().map(tray_text)
}

pub fn install(app: &App, core: Arc<Core>) -> tauri::Result<()> {
    let state = Arc::new(TrayState::default());
    app.manage(state.clone());
    let app_handle = app.handle().clone();
    let notification_state = state.clone();
    let notification_core = core.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            notification_state.notifications.notified().await;
            tokio::time::sleep(Duration::from_secs(2)).await;
            let batch = match notification_state.new_mail.lock() {
                Ok(mut batch) => std::mem::take(&mut *batch),
                Err(_) => return,
            };
            if batch.count != 0 {
                if let Err(error) = show_notification(&app_handle, &notification_core, batch) {
                    eprintln!("{error}");
                }
            }
        }
    });
    let text = unread_text(&core.db).unwrap_or_else(|_| tray_text(0));
    let show = MenuItem::with_id(app, "show_main", "显示主窗口", true, None::<&str>)?;
    let sync_now = MenuItem::with_id(app, "sync_now", "立即同步所有邮箱", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "退出 MailHub", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &sync_now, &exit])?;
    #[cfg(target_os = "linux")]
    let unread_label = {
        let item = MenuItem::new(app, &text, false, None::<&str>)?;
        menu.prepend(&item)?;
        item
    };
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip(text)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show_main" => show_main(app),
            "sync_now" => {
                let state = app.state::<Arc<TrayState>>().inner().clone();
                if !state.syncing.swap(true, Ordering::Relaxed) {
                    let app = app.clone();
                    let core = app.state::<Arc<Core>>().inner().clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = sync::run_all(&app, &core).await;
                        state.syncing.store(false, Ordering::Relaxed);
                    });
                }
            }
            "exit" => app.exit(0),
            _ => (),
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }
            ) {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let tray = builder.build(app)?;
    tauri::async_runtime::spawn(async move {
        loop {
            state.unread.notified().await;
            tokio::time::sleep(Duration::from_millis(250)).await;
            if let Ok(text) = unread_text(&core.db) {
                let _ = tray.set_tooltip(Some(&text));
                #[cfg(target_os = "linux")]
                let _ = unread_label.set_text(text);
            }
        }
    });
    Ok(())
}

pub fn refresh(app: &AppHandle) {
    if let Some(state) = app.try_state::<Arc<TrayState>>() {
        state.unread.notify_one();
    }
}

pub fn notify_new_mail(app: &AppHandle, core: &Core, ids: &[i64]) {
    let Some(&first) = ids.first() else { return };
    if !core
        .db
        .app_preferences()
        .is_ok_and(|p| p.notifications_enabled)
    {
        return;
    }
    if let Some(state) = app.try_state::<Arc<TrayState>>() {
        if let Ok(mut batch) = state.new_mail.lock() {
            let was_empty = batch.count == 0;
            batch.first_id.get_or_insert(first);
            batch.count += ids.len();
            if was_empty {
                state.notifications.notify_one();
            }
        }
    }
}

fn show_notification(app: &AppHandle, core: &Core, batch: NewMailBatch) -> Result<()> {
    if !core.db.app_preferences()?.notifications_enabled {
        return Ok(());
    }
    let notification = app.notification().builder();
    let notification = if batch.count == 1 {
        let Some((sender, subject)) = core
            .db
            .notification_details(batch.first_id.unwrap_or_default())?
        else {
            return Ok(());
        };
        notification
            .title(format!(
                "MailHub · {}",
                notification_line(&sender, "新邮件")
            ))
            .body(notification_line(&subject, "（无主题）"))
    } else {
        notification
            .title("MailHub")
            .body(format!("收到 {} 封新邮件", batch.count))
    };
    notification
        .show()
        .map_err(|_| Error::invalid("无法提交桌面邮件通知"))
}

fn notification_line(value: &str, fallback: &str) -> String {
    let sanitized: String = value
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    if sanitized.is_empty() {
        fallback.to_owned()
    } else {
        sanitized
    }
}

pub fn window_event(window: &Window, event: &WindowEvent) {
    if window.label() != MAIN_WINDOW {
        return;
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        if window.app_handle().tray_by_id(TRAY_ID).is_some()
            && window
                .try_state::<Arc<Core>>()
                .and_then(|core| core.db.app_preferences().ok())
                .is_some_and(|prefs| prefs.close_to_tray)
            && window.hide().is_ok()
        {
            api.prevent_close();
        }
    }
}
