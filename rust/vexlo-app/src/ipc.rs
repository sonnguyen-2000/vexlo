//! The one Tauri command the pages use: `ipc(channel, args)`, with the same channel names and answers as the Electron
//! `ipcMain.handle` calls. Channels that are not ported yet answer with an error the page shows.
use crate::{now_ms, Core, VERSION};
use serde_json::{json, Map, Value};
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State, WebviewWindow};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use vexlo_core::category::{category_of, folder_for};
use vexlo_core::queue::detect_kind;
use vexlo_core::util::unique_path;

fn ids(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect(),
        Some(Value::String(s)) => vec![s.clone()],
        _ => vec![],
    }
}

pub fn text(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

/// A finished download is counted in the statistics (they never get in the way of a download).
pub fn record_done(core: &Core, s: &Value) {
    let url = text(s, "url");
    let host = url
        .split("://")
        .nth(1)
        .and_then(|r| r.split(|c| c == '/' || c == '?' || c == '#').next())
        .map(|h| h.rsplit('@').next().unwrap_or(h))
        .map(|h| h.split(':').next().unwrap_or(h).to_ascii_lowercase())
        .map(|h| h.strip_prefix("www.").map(|x| x.to_string()).unwrap_or(h))
        .unwrap_or_default();
    let size = s.get("size").and_then(|x| x.as_f64()).unwrap_or(0.0);
    let got = s.get("downloaded").and_then(|x| x.as_f64()).unwrap_or(0.0);
    let name = { let f = text(s, "filename"); if f.is_empty() { url.clone() } else { f } };
    let kind = category_of(&name, &text(s, "kind")).id().to_string();
    let mut st = core.stats.lock().unwrap();
    st.record(size.max(got), &host, &kind, now_ms());
    let _ = st.save();
}

pub fn category_dir(core: &Core, name_or_url: &str, kind: &str) -> String {
    let base = core.setting_str("downloadDir");
    if core.setting_bool("categorize") {
        folder_for(Path::new(&base), name_or_url, kind).to_string_lossy().to_string()
    } else {
        base
    }
}

pub fn task_field(core: &Core, id: &str, k: &str) -> String {
    core.manager.get(id).map(|t| text(&t, k)).unwrap_or_default()
}

fn tally(t: &vexlo_core::stats::Tally) -> Value {
    json!({ "bytes": t.bytes, "count": t.count })
}

fn named(rows: &[(String, vexlo_core::stats::Tally)]) -> Value {
    Value::Array(rows.iter().map(|(n, t)| json!({ "name": n, "bytes": t.bytes, "count": t.count })).collect())
}

fn stats_json(core: &Core) -> Value {
    let s = core.stats.lock().unwrap().summary(now_ms(), 14);
    json!({
        "today": tally(&s.today), "week": tally(&s.week), "month": tally(&s.month), "total": tally(&s.total), "since": s.since,
        "days": s.days.iter().map(|d| json!({ "date": d.date, "bytes": d.bytes, "count": d.count })).collect::<Vec<_>>(),
        "hosts": named(&s.hosts), "types": named(&s.types),
    })
}

pub fn app_info(core: &Core) -> Value {
    json!({
        "version": VERSION, "port": core.setting_i64("port"), "token": core.setting_str("token"),
        "apiOk": core.api.lock().unwrap().is_some() && core.api_error.lock().unwrap().is_empty(),
        "apiError": core.api_error.lock().unwrap().clone(), "extensionDir": "",
        "platform": if cfg!(windows) { "win32" } else if cfg!(target_os = "macos") { "darwin" } else { "linux" },
        "defaultDir": core.setting_str("downloadDir"), "justUpdated": crate::update::just_updated(core),
    })
}

#[tauri::command]
pub async fn ipc(app: AppHandle, window: WebviewWindow, state: State<'_, Arc<Core>>, channel: String, args: Vec<Value>) -> Result<Value, String> {
    let core: Arc<Core> = state.inner().clone();
    let a = |i: usize| args.get(i);
    let vi = core.lang() == "vi";
    match channel.as_str() {
        "dl:list" => Ok(Value::Array(core.manager.list().into_iter().filter(|x| !x.get("pending").and_then(|p| p.as_bool()).unwrap_or(false)).collect())),
        "dl:add" => {
            let o = a(0).cloned().unwrap_or(Value::Null);
            let urls: Vec<String> = o
                .get("urls")
                .and_then(|u| u.as_array())
                .map(|l| l.iter().filter_map(|x| x.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
                .unwrap_or_default();
            let (mut out, mut errors) = (vec![], vec![]);
            let fixed_name = if urls.len() == 1 { text(&o, "filename") } else { String::new() };
            let fixed_dir = text(&o, "dir");
            for url in &urls {
                let kind = detect_kind(url, &text(&o, "kind"));
                let dir = if !fixed_dir.is_empty() { fixed_dir.clone() } else { category_dir(&core, if fixed_name.is_empty() { url } else { &fixed_name }, kind) };
                let wanted = o.get("connections").and_then(|c| c.as_f64()).filter(|c| *c != 0.0).unwrap_or(core.setting_i64("connections") as f64);
                let mut item = Map::new();
                item.insert("url".into(), json!(url));
                if !fixed_name.is_empty() {
                    item.insert("filename".into(), json!(fixed_name));
                }
                item.insert("dir".into(), json!(dir));
                let auto = core.setting_bool("categorize") && fixed_dir.is_empty() && fixed_name.is_empty();
                item.insert("autoBase".into(), json!(if auto { core.setting_str("downloadDir") } else { String::new() }));
                if let Some(q) = o.get("quality").and_then(|q| q.as_str()) {
                    item.insert("quality".into(), json!(q));
                }
                item.insert("connections".into(), json!(wanted));
                item.insert("start".into(), json!(o.get("start") != Some(&json!(false))));
                match core.manager.add(&Value::Object(item)) {
                    Ok(id) => out.push(json!(id)),
                    Err(e) => errors.push(json!({ "url": url, "error": e })),
                }
            }
            Ok(json!({ "ids": out, "errors": errors }))
        }
        "dl:pause" => {
            for id in ids(a(0)) {
                core.manager.pause(&id).await;
            }
            Ok(json!(true))
        }
        "dl:resume" => {
            for id in ids(a(0)) {
                core.manager.resume(&id);
            }
            Ok(json!(true))
        }
        "dl:remove" => {
            let del = a(1).and_then(|d| d.as_bool()).unwrap_or(false);
            for id in ids(a(0)) {
                core.manager.remove(&id, del).await;
            }
            Ok(json!(true))
        }
        "dl:taskLimit" => Ok(json!(core.manager.set_task_limit(&ids(a(0)), a(1).and_then(|k| k.as_f64()).unwrap_or(0.0)))),
        "dl:prioritize" => Ok(json!(core.manager.prioritize(&ids(a(0)), a(1).and_then(|m| m.as_str()) == Some("bottom")))),
        "dl:pauseAll" => {
            core.manager.pause_all().await;
            Ok(json!(true))
        }
        "dl:resumeAll" => {
            core.manager.resume_all();
            Ok(json!(true))
        }
        "dl:clearDone" => {
            for t in core.manager.list() {
                if text(&t, "status") == "done" {
                    core.manager.remove(&text(&t, "id"), false).await;
                }
            }
            Ok(json!(true))
        }
        "dl:open" => {
            let id = a(0).and_then(|i| i.as_str()).unwrap_or("");
            let p = task_field(&core, id, "path");
            if p.is_empty() || !Path::new(&p).exists() {
                return Ok(json!(if vi { "Không tìm thấy tệp (có thể đã bị xóa hoặc di chuyển)" } else { "File not found (it may have been deleted or moved)" }));
            }
            Ok(json!(app.opener().open_path(p, None::<&str>).err().map(|e| e.to_string()).unwrap_or_default()))
        }
        "dl:dragOut" => {
            // finished files dragged out of the window (a browser upload box, Explorer, a chat...)
            let ids: Vec<String> = a(0).and_then(|v| v.as_array()).map(|l| l.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
            let mut files: Vec<std::path::PathBuf> = vec![];
            for id in &ids {
                let p = task_field(&core, id, "path");
                if !p.is_empty() && Path::new(&p).is_file() {
                    let pb = std::path::PathBuf::from(p);
                    if !files.contains(&pb) {
                        files.push(pb);
                    }
                }
            }
            if !files.is_empty() {
                let win = window.clone();
                // the drag loop belongs to the window's own thread
                let _ = window.run_on_main_thread(move || {
                    let _ = drag::start_drag(
                        &win,
                        drag::DragItem::Files(files),
                        drag::Image::Raw(include_bytes!("../icons/tray.png").to_vec()),
                        |_, _| {},
                        drag::Options::default(),
                    );
                });
            }
            Ok(json!(true))
        }
        "dl:showInFolder" => {
            let id = a(0).and_then(|i| i.as_str()).unwrap_or("");
            let p = task_field(&core, id, "path");
            if !p.is_empty() && Path::new(&p).exists() {
                let _ = app.opener().reveal_item_in_dir(&p);
            } else {
                let dir = task_field(&core, id, "dir");
                if !dir.is_empty() && Path::new(&dir).exists() {
                    let _ = app.opener().open_path(dir, None::<&str>);
                }
            }
            Ok(json!(true))
        }
        "dl:openPage" => {
            let id = a(0).and_then(|i| i.as_str()).unwrap_or("");
            let page = core.manager.get(id).and_then(|t| t.get("meta").and_then(|m| m.get("page")).and_then(|p| p.as_str()).map(|s| s.to_string())).unwrap_or_default();
            if page.to_ascii_lowercase().starts_with("http://") || page.to_ascii_lowercase().starts_with("https://") {
                let _ = app.opener().open_url(page, None::<&str>);
                return Ok(json!(true));
            }
            Ok(json!(false))
        }
        "dl:preview" => {
            let id = a(0).and_then(|i| i.as_str()).unwrap_or("");
            let r = core.manager.preview(id).await;
            if r.get("ok") != Some(&json!(true)) {
                return Ok(json!({ "ok": false, "reason": r.get("reason").and_then(|x| x.as_str()).unwrap_or("error") }));
            }
            match app.opener().open_path(text(&r, "path"), None::<&str>) {
                Ok(_) => Ok(json!({ "ok": true, "done": r.get("done") == Some(&json!(true)) })),
                Err(e) => Ok(json!({ "ok": false, "reason": "open", "error": e.to_string() })),
            }
        }
        "dl:copyLink" => {
            let id = a(0).and_then(|i| i.as_str()).unwrap_or("");
            let url = task_field(&core, id, "url");
            if !url.is_empty() {
                let _ = app.clipboard().write_text(url);
            }
            Ok(json!(true))
        }
        "settings:get" => Ok(Value::Object(core.settings.lock().unwrap().clone())),
        "settings:set" => {
            let patch = a(0).and_then(|p| p.as_object()).cloned().unwrap_or_default();
            let (old_port, old_token) = (core.setting_i64("port"), core.setting_str("token"));
            let now = core.patch_settings(patch);
            core.save_settings();
            core.apply_settings(&app);
            if old_port != core.setting_i64("port") || old_token != core.setting_str("token") {
                crate::start_api(&core, &app).await;
            }
            let _ = app.emit("settings:changed", Value::Object(now.clone()));
            Ok(Value::Object(now))
        }
        "app:info" => Ok(app_info(&core)),
        "dialog:chooseFolder" => {
            let start = a(0).and_then(|d| d.as_str()).filter(|d| !d.is_empty()).map(|d| d.to_string()).unwrap_or_else(|| core.setting_str("downloadDir"));
            let app2 = app.clone();
            let picked = tauri::async_runtime::spawn_blocking(move || {
                let mut b = app2.dialog().file();
                if !start.is_empty() {
                    b = b.set_directory(start);
                }
                b.blocking_pick_folder()
            })
            .await
            .map_err(|e| e.to_string())?;
            Ok(json!(picked.map(|p| p.to_string()).unwrap_or_default()))
        }
        "grab:scan" => Ok(vexlo_net::scan::scan_page(&core.manager.client(), a(0).and_then(|u| u.as_str()).unwrap_or("")).await),
        "grab:add" => {
            let o = a(0).cloned().unwrap_or(Value::Null);
            let page = text(&o, "page");
            let list: Vec<Value> = o.get("items").and_then(|i| i.as_array()).map(|l| l.iter().take(1000).cloned().collect()).unwrap_or_default();
            let (mut added, mut skipped) = (0, 0);
            for it in list {
                let url = text(&it, "url");
                let low = url.to_ascii_lowercase();
                if !(low.starts_with("http://") || low.starts_with("https://")) {
                    skipped += 1;
                    continue;
                }
                let kind = detect_kind(&url, "");
                let dir = category_dir(&core, &url, kind);
                let tasks: Vec<_> = core.manager.list().iter().map(crate::external::dup_task).collect();
                let q = vexlo_core::dupes::Query { url: url.clone(), filename: String::new(), dir: dir.clone(), page: String::new(), title: String::new(), kind: Some(kind.to_string()) };
                if let Some(vexlo_core::dupes::Duplicate::Active { .. }) = vexlo_core::dupes::find_duplicate(&tasks, &q, &|p| Path::new(p).exists(), "") {
                    skipped += 1;
                    continue;
                }
                let mut item = Map::new();
                item.insert("url".into(), json!(url));
                item.insert("kind".into(), json!(kind));
                item.insert("dir".into(), json!(dir));
                item.insert("autoBase".into(), json!(if core.setting_bool("categorize") { core.setting_str("downloadDir") } else { String::new() }));
                item.insert("connections".into(), json!(core.setting_i64("connections")));
                item.insert("start".into(), json!(true));
                if !page.is_empty() {
                    item.insert("headers".into(), json!({ "referer": page }));
                    item.insert("meta".into(), json!({ "page": page, "referer": page }));
                }
                match core.manager.add(&Value::Object(item)) {
                    Ok(_) => added += 1,
                    Err(_) => skipped += 1,
                }
            }
            Ok(json!({ "added": added, "skipped": skipped }))
        }
        "stats:get" => Ok(stats_json(&core)),
        "stats:reset" => {
            let mut st = core.stats.lock().unwrap();
            st.reset(now_ms());
            let _ = st.save();
            Ok(json!(true))
        }
        "confirm:get" => {
            let label = window.label().to_string();
            let (id, replaced, info) = match core.confirms.lock().unwrap().get(&label) {
                Some(c) => (c.id.clone(), c.replaced, c.info.clone()),
                None => return Ok(Value::Null),
            };
            if let Some(i) = info {
                return Ok(i);
            }
            let mut snap = match core.manager.get(&id) {
                Some(t) => t,
                None => return Ok(Value::Null),
            };
            if let Some(o) = snap.as_object_mut() {
                let dir = o.get("dir").cloned().unwrap_or(json!(""));
                o.insert("suggestedDir".into(), dir);
                o.insert("probing".into(), json!(true));
                o.insert("replaced".into(), json!(replaced));
            }
            Ok(snap)
        }
        "confirm:check" => {
            let o = a(0).cloned().unwrap_or(Value::Null);
            let (name, dir) = (text(&o, "filename"), text(&o, "dir"));
            if name.is_empty() || dir.is_empty() || !Path::new(&dir).join(&name).exists() {
                return Ok(json!(""));
            }
            let alt = unique_path(Path::new(&dir), &name, &Default::default());
            let alt = alt.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            Ok(json!(if vi {
                format!("Tệp \"{}\" đã có trong thư mục này. Bản mới sẽ được lưu thành \"{}\".", name, alt)
            } else {
                format!("The file \"{}\" already exists in this folder. The new one will be saved as \"{}\".", name, alt)
            }))
        }
        "confirm:resolve" => {
            let label = window.label().to_string();
            let id = match core.confirms.lock().unwrap().get_mut(&label) {
                Some(c) => {
                    c.done = true;
                    c.id.clone()
                }
                None => return Ok(json!(false)),
            };
            let res = a(0).cloned().unwrap_or(Value::Null);
            let action = text(&res, "action");
            if action == "cancel" {
                core.manager.remove(&id, false).await;
            } else {
                let mut patch = Map::new();
                for k in ["filename", "dir", "quality", "connections"] {
                    if let Some(v) = res.get(k) {
                        patch.insert(k.to_string(), v.clone());
                    }
                }
                core.manager.update(&id, &Value::Object(patch));
                core.manager.confirm(&id, action == "start");
                if action == "start" {
                    crate::progress::open_progress(&app, &core, &id);
                }
            }
            if res.get("dontAsk") == Some(&json!(true)) {
                let mut p = Map::new();
                p.insert("confirm".into(), json!(false));
                let now = core.patch_settings(p);
                core.save_settings();
                let _ = app.emit("settings:changed", Value::Object(now));
            }
            let _ = window.close();
            Ok(json!(true))
        }
        "confirm:resize" => {
            let h = a(0).and_then(|h| h.as_f64()).unwrap_or(260.0).clamp(200.0, 720.0);
            if window.label().starts_with("confirm-") {
                let _ = window.set_size(tauri::LogicalSize::new(440.0, h));
                if !window.is_visible().unwrap_or(true) {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            Ok(Value::Null)
        }
        "progress:get" => Ok(crate::progress::task_of(window.label()).and_then(|id| core.manager.get(id)).unwrap_or(Value::Null)),
        "progress:close" => {
            if crate::progress::task_of(window.label()).is_some() {
                let _ = window.close();
            }
            Ok(json!(true))
        }
        "ytdlp:status" => Ok(core.manager.ytdlp_status().await),
        "ytdlp:update" => Ok(core.manager.ytdlp_update().await),
        "dl:hash" => Ok(crate::misc::hash(&app, &core, a(0).and_then(|i| i.as_str()).unwrap_or("")).await),
        "dl:scan" => Ok(crate::misc::scan(&app, &core, a(0).and_then(|i| i.as_str()).unwrap_or("")).await),
        "app:exportList" => Ok(crate::misc::export_list(&app, &core).await),
        "app:importList" => Ok(crate::misc::import_list(&app, &core).await),
        "app:exportLog" => Ok(crate::misc::export_log(&app, &core).await),
        "app:repair" => Ok(crate::misc::repair(&core).await),
        "app:releaseNotes" => Ok(crate::misc::release_notes(&app)),
        "app:whatsNew" => Ok(Value::Null),
        "app:openExtensionFolder" => {
            let dir = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("extension")));
            match dir.filter(|d| d.exists()) {
                Some(d) => {
                    let _ = app.opener().open_path(d.to_string_lossy().to_string(), None::<&str>);
                    Ok(json!(true))
                }
                None => Ok(json!(false)),
            }
        }
        "update:check" => Ok(crate::update::check(&app, &core).await),
        "update:status" => Ok(crate::update::status(&core)),
        "update:install" => {
            let (app2, core2) = (app.clone(), core.clone());
            tauri::async_runtime::spawn(async move { crate::update::apply(&app2, &core2).await });
            Ok(json!(true))
        }
        "after:get" => Ok(crate::after::get(&core)),
        "after:set" => Ok(crate::after::set(&app, &core, a(0).and_then(|v| v.as_str()).unwrap_or("none"))),
        "after:countdown" => Ok(crate::after::countdown(&core, window.label())),
        "after:now" => {
            crate::after::now(&app, &core, window.label());
            Ok(json!(true))
        }
        "after:cancel" => {
            crate::after::cancel(&app, &core, window.label());
            Ok(json!(true))
        }
        "rec:do" => Ok(crate::recovery::act(&app, &core, a(0).and_then(|v| v.as_str()).unwrap_or("")).await),
        "dl:refresh" => {
            let list = ids(a(0));
            Ok(crate::refresh::press(&core, &list))
        }
        "dl:extract" | "archive:list" | "archive:extract" => {
            let id = a(0).and_then(|i| i.as_str()).unwrap_or("");
            let file = task_field(&core, id, "path");
            if file.is_empty() || !Path::new(&file).exists() || !vexlo_net::extract::is_archive(&file) {
                return Ok(json!({ "ok": false, "error": "not an archive" }));
            }
            let tool_dir = core.setting_str("extractToolDir");
            let cut = |v: Option<&Value>| v.and_then(|x| x.as_str()).map(|s| s.chars().take(256).collect::<String>()).unwrap_or_default();
            if channel == "archive:list" {
                return Ok(vexlo_net::extract::list_entries(&file, &cut(a(1)), &tool_dir).await);
            }
            if channel == "dl:extract" {
                let pw = cut(a(1));
                let r = crate::extract::run_extract(&app, &core, &file, &pw, false, "").await;
                return Ok(crate::extract::for_main_window(r, &pw));
            }
            let o = a(1).cloned().unwrap_or(Value::Null);
            let given = text(&o, "dest").trim().to_string();
            let base = if given.is_empty() { Path::new(&file).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default() } else { given };
            if !Path::new(&base).is_absolute() {
                return Ok(json!({ "ok": false, "error": "bad folder" }));
            }
            let dest = if o.get("sub").map(|s| match s { Value::Bool(b) => *b, Value::Null => false, Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0, Value::String(t) => !t.is_empty(), _ => true }).unwrap_or(false) {
                vexlo_net::extract::dir_in(&file, Path::new(&base))
            } else {
                base
            };
            let pw = cut(o.get("password"));
            let r = crate::extract::run_extract(&app, &core, &file, &pw, false, &dest).await;
            Ok(crate::extract::for_main_window(r, &pw))
        }
        "extract:get" => Ok(crate::extract::get(&core, window.label())),
        "extract:cancel" => {
            crate::extract::cancel(&core, window.label());
            Ok(json!(true))
        }
        "extract:folder" => match crate::extract::folder_target(&core, window.label()) {
            Some((p, true)) => {
                let _ = app.opener().open_path(p, None::<&str>);
                Ok(json!(true))
            }
            Some((p, false)) => {
                let _ = app.opener().reveal_item_in_dir(&p);
                Ok(json!(true))
            }
            None => Ok(json!(false)),
        },
        "extract:close" => {
            if window.label().starts_with("extract-") {
                let _ = window.close();
            }
            Ok(json!(true))
        }
        other => Err(format!("{} ({})", if vi { "Chức năng này chưa có trong bản Rust" } else { "Not available in the Rust build yet" }, other)),
    }
}
