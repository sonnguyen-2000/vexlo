//! Start-up guard and recovery window (port of the same part of `src/main/main.js`): when start-up has not finished after
//! 15 seconds a small window offers the ways out: look for a newer version, check and repair, reset the settings.
use crate::notify::say;
use crate::{Core, BRIDGE};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager as _, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;

const LABEL: &str = "recovery";
pub static STARTED: AtomicBool = AtomicBool::new(false);

pub fn watch(app: AppHandle, core: Arc<Core>) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(15)).await;
        if !STARTED.load(Ordering::SeqCst) {
            core.log("start-up is taking too long: opening the recovery window");
            open(&app, &core);
        }
    });
}

/// Start-up finished: a recovery window that was already open is not needed any more.
pub fn started(app: &AppHandle) {
    STARTED.store(true, Ordering::SeqCst);
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.close();
    }
}

fn open(app: &AppHandle, core: &Arc<Core>) {
    if app.get_webview_window(LABEL).is_some() {
        return;
    }
    let url = WebviewUrl::App(format!("recovery.html?lang={}", core.lang()).into());
    let _ = WebviewWindowBuilder::new(app, LABEL, url).title("Vexlo").inner_size(560.0, 520.0).resizable(false).maximizable(false).initialization_script(BRIDGE).build();
}

fn log_tail(core: &Core, n: usize) -> String {
    let t = std::fs::read_to_string(core.data_dir.join("vexlo-rust.log")).unwrap_or_default();
    let lines: Vec<&str> = t.trim().split('\n').collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// `rec:do`
pub async fn act(app: &AppHandle, core: &Arc<Core>, action: &str) -> Value {
    match action {
        "info" => json!({
            "log": log_tail(core, 8),
            "update": crate::update::status(core),
            "text": {
                "title": say(core, "Vexlo đang khởi động chậm hoặc bị kẹt", "Vexlo is starting slowly or is stuck"),
                "body": say(core, "Bạn vẫn có thể cập nhật lên bản mới (thường là cách sửa nhanh nhất) hoặc đặt lại cài đặt. Dữ liệu và danh sách tải không bị xóa.", "You can still update to a newer version (usually the quickest fix) or reset the settings. Your data and download list are not deleted."),
                "update": say(core, "Kiểm tra cập nhật", "Check for updates"),
                "install": say(core, "Cài bản mới", "Install the new version"),
                "repair": say(core, "Kiểm tra & sửa lỗi", "Check and repair"),
                "reset": say(core, "Đặt lại cài đặt", "Reset settings"),
                "folder": say(core, "Mở thư mục dữ liệu", "Open the data folder"),
                "restart": say(core, "Khởi động lại", "Restart"),
                "checking": say(core, "Đang kiểm tra bản mới…", "Looking for a newer version…"),
                "downloading": say(core, "Đang tải bản mới…", "Downloading the new version…"),
                "ready": say(core, "Đã tải xong bản", "Downloaded version"),
                "latest": say(core, "Bạn đang dùng bản mới nhất.", "You are on the latest version."),
                "error": say(core, "Không kiểm tra được", "Could not check"),
                "dev": say(core, "Bản chạy thử không có cập nhật.", "A test build has no updates."),
            },
        }),
        "update" => crate::update::check(app, core).await,
        "install" => {
            let (app, core) = (app.clone(), core.clone());
            tauri::async_runtime::spawn(async move { crate::update::apply(&app, &core).await });
            json!(true)
        }
        "repair" => {
            let mut lines = match crate::misc::repair(core).await {
                Value::Array(a) => a,
                _ => vec![],
            };
            lines.push(json!(say(core, "Đã kiểm tra xong.", "Check finished.")));
            Value::Array(lines)
        }
        "reset" => {
            // the old file is kept next to it, never deleted
            let f = vexlo_net::settings::file_in(&core.data_dir);
            let _ = std::fs::rename(&f, core.data_dir.join(format!("settings.json.old-{}", crate::now_ms())));
            core.quitting.store(true, Ordering::SeqCst);
            app.restart()
        }
        "folder" => {
            let _ = app.opener().open_path(core.data_dir.to_string_lossy().to_string(), None::<&str>);
            json!(true)
        }
        "restart" => {
            core.quitting.store(true, Ordering::SeqCst);
            app.restart()
        }
        _ => json!(false),
    }
}
