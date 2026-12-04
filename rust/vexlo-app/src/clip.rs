//! Optional: offer to download when a link is copied (off by default; reads the clipboard only while the setting is on).
//! Electron showed a notification to click; notifications cannot be clicked here, so the usual confirmation window opens instead.
use crate::external::AppBackend;
use crate::Core;
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;
use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;
use vexlo_net::api::ApiBackend;

/// The link worth offering for what was copied ("" for none).
pub fn link_in(text: &str) -> String {
    let found = vexlo_core::grab::download_link_in(text);
    if !found.is_empty() {
        return found;
    }
    let one = text.trim();
    if one.chars().count() < 2048 && !one.chars().any(char::is_whitespace) && vexlo_core::ytdlp::is_media_url(one) {
        one.to_string()
    } else {
        String::new()
    }
}

pub fn start(app: AppHandle, core: Arc<Core>) {
    tauri::async_runtime::spawn(async move {
        let backend = AppBackend { core: core.clone(), app: app.clone() };
        let mut last: Option<String> = None;
        loop {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            if !core.setting_bool("clipboardWatch") {
                last = None; // what is on the clipboard when it is switched on is not offered
                continue;
            }
            let text = match app.clipboard().read_text() {
                Ok(t) => t,
                Err(_) => continue,
            };
            if last.is_none() || last.as_deref() == Some(text.as_str()) {
                last = Some(text);
                continue;
            }
            last = Some(text.clone());
            let url = link_in(&text);
            if url.is_empty() {
                continue;
            }
            let known = core.manager.list().iter().any(|t| t.get("url").and_then(|u| u.as_str()) == Some(url.as_str()) && t.get("status").and_then(|s| s.as_str()) != Some("error"));
            if !known {
                let _ = backend.add(vec![json!({ "url": url })], true);
            }
        }
    });
}
