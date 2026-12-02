//! System notifications (shown only when the "notify" setting is on).
use crate::Core;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

pub fn notify(app: &AppHandle, core: &Core, title: &str, body: &str) {
    if !core.setting_bool("notify") {
        return;
    }
    let _ = app.notification().builder().title(title).body(body).show();
}

/// Same text in both languages of the app.
pub fn say(core: &Core, vi: &'static str, en: &'static str) -> &'static str {
    if core.lang() == "vi" { vi } else { en }
}
