//! Downloads that come from the browser extension: duplicate check, then either start at once or show the
//! confirmation window (port of `handleExternalAdd` / `openConfirm` of `src/main/main.js`).
use crate::ipc::{category_dir, task_field, text};
use crate::{Core, BRIDGE};
use futures_util::future::BoxFuture;
use serde_json::{json, Map, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager as _, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tokio::sync::broadcast;
use vexlo_core::dupes::{find_duplicate, Duplicate, Query, Task};
use vexlo_core::queue::detect_kind;
use vexlo_net::api::ApiBackend;

/// One open confirmation window.
pub struct Confirm {
    pub id: String,
    pub done: bool,
    pub replaced: bool,
    /// what the probe found, kept so a page that was slow to start still gets it
    pub info: Option<Value>,
}

pub struct AppBackend {
    pub core: Arc<Core>,
    pub app: AppHandle,
}

pub fn dup_task(t: &Value) -> Task {
    let meta = t.get("meta").cloned().unwrap_or(Value::Null);
    Task {
        id: text(t, "id"),
        url: text(t, "url"),
        filename: text(t, "filename"),
        path: text(t, "path"),
        status: text(t, "status"),
        pending: t.get("pending").and_then(|p| p.as_bool()).unwrap_or(false),
        kind: t.get("kind").and_then(|k| k.as_str()).map(|k| k.to_string()),
        page: text(&meta, "page"),
        title: text(&meta, "title"),
    }
}

impl AppBackend {
    fn add_one(&self, it: &Value, ask: bool, follow: bool) -> Result<String, String> {
        let core = &self.core;
        let url = text(it, "url");
        let kind = detect_kind(&url, &text(it, "kind"));
        let meta = it.get("meta").cloned().unwrap_or(Value::Null);
        let page = if !text(&meta, "page").is_empty() { text(&meta, "page") } else { text(it, "page") };
        // a link the user asked to refresh: the capture continues that download (or replaces it) and starts at once
        let mut refreshed = crate::refresh::take(core, &page);
        let rk = crate::refresh::key(&page, kind);
        if !refreshed.is_empty() {
            core.refresh.lock().unwrap().just.insert(rk.clone(), (Instant::now(), String::new()));
            if let Some(old) = core.manager.get(&refreshed) {
                let want = it.get("size").and_then(|s| s.as_f64().or_else(|| s.as_str().and_then(|x| x.trim().parse().ok()))).unwrap_or(0.0);
                let have = old.get("size").and_then(|s| s.as_f64()).unwrap_or(0.0);
                let got = old.get("downloaded").and_then(|s| s.as_f64()).unwrap_or(0.0);
                let st = text(&old, "status");
                // a plain file with data already on disk keeps it: continue with the new address instead of starting over
                if kind == "file" && text(&old, "kind") == "file" && got > 0.0 && (st == "error" || st == "paused") && (have == 0.0 || want == 0.0 || want == have) {
                    core.refresh.lock().unwrap().just.insert(rk.clone(), (Instant::now(), refreshed.clone()));
                    if core.manager.relink(&refreshed, &url, it.get("headers"), want as u64) {
                        return Ok(refreshed);
                    }
                    core.refresh.lock().unwrap().just.remove(&rk);
                    refreshed = String::new();
                }
            }
        } else {
            let j = core.refresh.lock().unwrap().just.get(&rk).cloned();
            if let Some((at, id)) = j {
                if at.elapsed() < Duration::from_secs(20) && !id.is_empty() {
                    return Ok(id); // same page, same kind, moments after a refresh: not a second download
                }
            }
        }
        let ask = ask && refreshed.is_empty();
        let given_name = text(it, "filename");
        let dir = category_dir(core, if given_name.is_empty() { &url } else { &given_name }, kind);
        let tasks: Vec<Task> = core.manager.list().iter().map(dup_task).collect();
        let q = Query { url: url.clone(), filename: given_name.clone(), dir: dir.clone(), page, title: text(&meta, "title"), kind: Some(kind.to_string()) };
        let dup = find_duplicate(&tasks, &q, &|p| Path::new(p).exists(), "");
        if let Some(Duplicate::Active { task }) = &dup {
            return Ok(task.clone()); // already in the list: never download twice
        }
        let replaced = matches!(dup, Some(Duplicate::Error { .. }));
        let filename = if !given_name.is_empty() {
            given_name
        } else if let Some(Duplicate::Error { task }) = &dup {
            task_field(core, task, "filename") // failed before: keep the plain name
        } else {
            String::new()
        };
        let mut item: Map<String, Value> = it.as_object().cloned().unwrap_or_default();
        item.remove("filename");
        if !filename.is_empty() {
            item.insert("filename".into(), json!(filename));
        }
        let auto = core.setting_bool("categorize") && filename.is_empty();
        item.insert("dir".into(), json!(dir));
        item.insert("autoBase".into(), json!(if auto { core.setting_str("downloadDir") } else { String::new() }));
        item.insert("connections".into(), json!(core.setting_i64("connections")));
        item.insert("start".into(), json!(!ask));
        item.insert("pending".into(), json!(ask));
        // failed before: the old entry goes away, the new one takes its place (its file is not deleted)
        if let Some(Duplicate::Error { task }) = &dup {
            let (m, old) = (core.manager.clone(), task.clone());
            tauri::async_runtime::spawn(async move { m.remove(&old, false).await });
        }
        // the windows of the downloads this one replaces would stay behind, stuck on their error: close them, the new one takes the spot
        let mut old_pos = None;
        // finished downloads of the same file whose file is gone from the disk: only the new one stays in the list
        let mut gone: Vec<String> = vec![];
        for t in &tasks {
            let same_url = crate::refresh::strip_hash(&t.url) == crate::refresh::strip_hash(&url);
            let same_name = !filename.is_empty() && t.filename.eq_ignore_ascii_case(&filename);
            if t.status == "done" && !t.path.is_empty() && !Path::new(&t.path).exists() && (same_url || same_name || t.id == refreshed) {
                gone.push(t.id.clone());
            }
        }
        for old in [refreshed.clone(), match &dup { Some(Duplicate::Error { task }) => task.clone(), _ => String::new() }].into_iter().chain(gone.iter().cloned()) {
            if !old.is_empty() {
                old_pos = crate::progress::close_progress(&self.app, &old).or(old_pos);
            }
        }
        for old in gone {
            let m = core.manager.clone();
            tauri::async_runtime::spawn(async move { m.remove(&old, false).await });
        }
        let id = core.manager.add(&Value::Object(item))?;
        if !refreshed.is_empty() {
            let mut g = core.refresh.lock().unwrap();
            g.just.insert(rk, (Instant::now(), id.clone()));
            let n = g.auto.get(&refreshed).copied().unwrap_or(0);
            g.auto.insert(id.clone(), n); // the new download inherits the count: no endless refresh loop
        }
        if ask {
            open_confirm(&self.app, core, &id, replaced);
        } else if follow {
            crate::progress::open_progress_at(&self.app, core, &id, old_pos);
        } else if old_pos.is_some() {
            crate::progress::open_progress_at(&self.app, core, &id, old_pos); // it was followed before: keep following the new one
        }
        Ok(id)
    }
}

impl ApiBackend for AppBackend {
    fn list(&self) -> Vec<Value> {
        self.core.manager.list()
    }

    fn exists(&self, id: &str) -> bool {
        self.core.manager.exists(id)
    }

    fn add(&self, items: Vec<Value>, _show: bool) -> Result<Vec<Value>, String> {
        let ask = self.core.setting_bool("confirm") && items.len() <= 3;
        let mut ids = vec![];
        for it in &items {
            ids.push(json!(self.add_one(it, ask, items.len() <= 3)?));
        }
        Ok(ids)
    }

    fn pause(&self, id: &str) -> BoxFuture<'static, ()> {
        let (m, id) = (self.core.manager.clone(), id.to_string());
        Box::pin(async move { m.pause(&id).await })
    }

    fn resume(&self, id: &str) {
        self.core.manager.resume(id);
    }

    fn remove(&self, id: &str, delete_file: bool) -> BoxFuture<'static, ()> {
        let (m, id) = (self.core.manager.clone(), id.to_string());
        Box::pin(async move { m.remove(&id, delete_file).await })
    }

    fn settings(&self) -> Value {
        json!({ "confirm": self.core.setting_bool("confirm") })
    }

    fn refresh_pending(&self) -> Value {
        crate::refresh::pending(&self.core)
    }

    /// The extension asks for the window when it sends a download; Vexlo stays in the tray (the progress or the
    /// confirmation window is all that appears), exactly like the Electron app, whose handler does nothing.
    fn show_window(&self) {}

    fn subscribe(&self) -> broadcast::Receiver<(String, Value)> {
        self.core.manager.subscribe()
    }
}

/// The small "download information" window. Closing it without choosing cancels the download.
pub fn open_confirm(app: &AppHandle, core: &Arc<Core>, id: &str, replaced: bool) {
    let label = format!("confirm-{}", id);
    let lang = core.lang();
    core.confirms.lock().unwrap().insert(label.clone(), Confirm { id: id.to_string(), done: false, replaced, info: None });
    let url = WebviewUrl::App(format!("confirm.html?lang={}", lang).into());
    let built = WebviewWindowBuilder::new(app, &label, url)
        .title(if lang == "vi" { "Thông tin tải xuống" } else { "Download information" })
        .inner_size(440.0, 260.0)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .always_on_top(true)
        .visible(false)
        .initialization_script(BRIDGE)
        .build();
    let win = match built {
        Ok(w) => w,
        Err(_) => {
            // never lose the download because the window could not be made: just start it
            core.confirms.lock().unwrap().remove(&label);
            core.manager.confirm(id, true);
            return;
        }
    };
    {
        let (core, label, id) = (core.clone(), label.clone(), id.to_string());
        win.on_window_event(move |ev| {
            if let WindowEvent::Destroyed = ev {
                let c = core.confirms.lock().unwrap().remove(&label);
                if matches!(c, Some(ref c) if !c.done) {
                    let (core, id) = (core.clone(), id.clone());
                    tauri::async_runtime::spawn(async move { core.manager.remove(&id, false).await });
                }
            }
        });
    }
    // show it even if the page never reports its height
    {
        let (app, label) = (app.clone(), label.clone());
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(1800)).await;
            if let Some(w) = app.get_webview_window(&label) {
                if !w.is_visible().unwrap_or(true) {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
        });
    }
    // ask the server about the link; the page gets the answer as an event (and by `confirm:get` if it was late)
    let (core, app, id) = (core.clone(), app.clone(), id.to_string());
    tauri::async_runtime::spawn(async move {
        let mut info = match core.manager.probe_info(&id).await {
            Some(i) => i,
            None => return,
        };
        let name = if text(&info, "filename").is_empty() { text(&info, "url") } else { text(&info, "filename") };
        let dir = category_dir(&core, &name, &text(&info, "kind"));
        if let Some(o) = info.as_object_mut() {
            o.insert("suggestedDir".into(), json!(dir));
            o.insert("replaced".into(), json!(replaced));
        }
        if let Some(c) = core.confirms.lock().unwrap().get_mut(&label) {
            c.info = Some(info.clone());
        }
        let _ = app.emit_to(label.as_str(), "confirm:info", info.clone());
        // the page may only load its own files, so the video's picture is fetched here and handed over as data
        let picture = info.get("media").and_then(|m| m.get("thumbnail")).and_then(|t| t.as_str()).unwrap_or("").to_string();
        if !picture.is_empty() {
            let thumb = core.manager.thumb_data(&picture).await;
            if let Some(m) = info.get_mut("media").and_then(|m| m.as_object_mut()) {
                m.insert("thumbnail".into(), json!(""));
                m.insert("thumb".into(), json!(thumb));
            }
        }
        if let Some(c) = core.confirms.lock().unwrap().get_mut(&label) {
            c.info = Some(info.clone());
        }
        let _ = app.emit_to(label.as_str(), "confirm:info", info.clone());
        tokio::time::sleep(std::time::Duration::from_millis(900)).await;
        let _ = app.emit_to(label.as_str(), "confirm:info", info);
    });
}
