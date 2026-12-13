//! The small window that follows one download (port of `openProgress` of `src/main/main.js`).
//! Closing it only hides it; the download keeps going.
use crate::{Core, BRIDGE};
use std::sync::Arc;
use tauri::{AppHandle, Manager as _, WebviewUrl, WebviewWindowBuilder};

const PREFIX: &str = "progress-";

/// The task a progress window follows (its label is `progress-<task id>`).
pub fn task_of(label: &str) -> Option<&str> {
    label.strip_prefix(PREFIX)
}

/// Brings the window to the front once, then it is a normal window: switching to another app covers it.
fn pop_on_top(core: &Core, w: &tauri::WebviewWindow) {
    if core.setting_bool("progressFloat") {
        let _ = w.set_always_on_top(true);
        let _ = w.set_always_on_top(false);
    }
}

pub fn open_progress(app: &AppHandle, core: &Arc<Core>, id: &str) {
    if !core.setting_bool("progressWindow") || !core.manager.exists(id) {
        return;
    }
    let label = format!("{}{}", PREFIX, id);
    if let Some(w) = app.get_webview_window(&label) {
        pop_on_top(core, &w);
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let others = app.webview_windows().keys().filter(|l| l.starts_with(PREFIX)).count();
    let step = (others % 6) as f64 * 28.0;
    let url = WebviewUrl::App(format!("progress.html?lang={}", core.lang()).into());
    let mut b = WebviewWindowBuilder::new(app, &label, url)
        .title(if core.lang() == "vi" { "Đang tải" } else { "Downloading" })
        .inner_size(440.0, 210.0)
        .resizable(false)
        .maximizable(false)
        .focused(false) // raised to the front, but the keyboard stays where it was
        .initialization_script(BRIDGE);
    if step > 0.0 {
        b = b.position(160.0 + step, 140.0 + step);
    }
    if let Ok(w) = b.build() {
        pop_on_top(core, &w);
    }
}

/// Closes the progress window of a task that is being replaced (a refreshed link starts a new task); returns where it was.
pub fn close_progress(app: &AppHandle, id: &str) -> Option<tauri::PhysicalPosition<i32>> {
    let w = app.get_webview_window(&format!("{}{}", PREFIX, id))?;
    let pos = w.outer_position().ok();
    let _ = w.destroy();
    pos
}

/// Like `open_progress`, but the window appears where `at` was (the one of the task it replaces).
pub fn open_progress_at(app: &AppHandle, core: &Arc<Core>, id: &str, at: Option<tauri::PhysicalPosition<i32>>) {
    open_progress(app, core, id);
    if let (Some(p), Some(w)) = (at, app.get_webview_window(&format!("{}{}", PREFIX, id))) {
        let _ = w.set_position(p);
    }
}
