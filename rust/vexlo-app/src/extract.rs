//! The extraction window and the jobs behind it (port of `createExtractJob` / `runExtract` of `src/main/main.js`).
use crate::{Core, BRIDGE};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager as _, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use vexlo_core::archive::Code;
use vexlo_net::extract::{self, Cancel, Outcome};

/// One extraction that has a window.
pub struct Job {
    pub file: String,
    pub auto: bool,
    pub cancel: Arc<Cancel>,
    pub dest: Mutex<String>,
    pub state: Mutex<Value>,
    pub shown: AtomicBool,
}

static NEXT: AtomicU64 = AtomicU64::new(1);

fn reason_text(reason: &str) -> &'static str {
    match reason {
        "password" => "File nén có mật khẩu. Bấm chuột phải vào tệp, chọn \"Giải nén tại đây\" rồi nhập mật khẩu.",
        "corrupt" => "File nén bị lỗi hoặc tải chưa trọn vẹn. Hãy thử tải lại, hoặc mở bằng WinRAR để xem chi tiết.",
        "format" => "Không nhận ra định dạng file, hoặc là một phần của bộ nhiều tệp (part1, part2...). Hãy tải đủ các phần rồi mở phần đầu bằng WinRAR.",
        "missing" => "Không tìm thấy chương trình giải nén. Hãy cài WinRAR hoặc 7-Zip.",
        "space" => "Ổ đĩa không đủ chỗ trống để giải nén.",
        _ => "Không rõ nguyên nhân. Hãy thử mở file bằng WinRAR để xem thông báo lỗi.",
    }
}

fn file_name(p: &str) -> String {
    p.rsplit(|c| c == '/' || c == '\\').next().unwrap_or(p).to_string()
}

fn push(app: &AppHandle, label: &str, job: &Job) {
    let st = job.state.lock().unwrap().clone();
    let _ = app.emit_to(label, "extract:update", st);
}

fn set(job: &Job, f: impl FnOnce(&mut serde_json::Map<String, Value>)) {
    if let Some(o) = job.state.lock().unwrap().as_object_mut() {
        f(o);
    }
}

fn reveal(app: &AppHandle, label: &str, job: &Job) {
    if job.shown.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.show();
    }
}

fn open_window(app: &AppHandle, core: &Arc<Core>, label: &str, job: &Arc<Job>) {
    let vi = core.lang() == "vi";
    let url = WebviewUrl::App(format!("extract.html?lang={}", core.lang()).into());
    let built = WebviewWindowBuilder::new(app, label, url)
        .title(if vi { "Giải nén" } else { "Extract" })
        .inner_size(440.0, 200.0)
        .resizable(false)
        .maximizable(false)
        .visible(false)
        .initialization_script(BRIDGE)
        .build();
    if let Ok(win) = built {
        let (core, label) = (core.clone(), label.to_string());
        let _ = job;
        win.on_window_event(move |ev| {
            if let WindowEvent::Destroyed = ev {
                core.extracts.lock().unwrap().remove(&label);
            }
        });
    }
}

fn attempts_json(a: &[vexlo_core::archive::Attempt]) -> Vec<Value> {
    a.iter()
        .map(|x| {
            let code = match x.code {
                Code::Num(n) => json!(n),
                Code::Other => json!("?"),
            };
            json!({ "name": x.name, "code": code, "msg": x.msg })
        })
        .collect()
}

/// Extract `file` (into `dest`, or into a new folder next to it) with a progress window.
/// Answers like the Electron app: `{ok, dir, with}`, `{ok:false, canceled}` or `{ok:false, error, attempts, reason}`.
pub async fn run_extract(app: &AppHandle, core: &Arc<Core>, file: &str, password: &str, auto: bool, dest: &str) -> Value {
    let label = format!("extract-{}", NEXT.fetch_add(1, Ordering::SeqCst));
    let job = Arc::new(Job {
        file: file.to_string(),
        auto,
        cancel: Cancel::new(),
        dest: Mutex::new(String::new()),
        state: Mutex::new(json!({
            "name": file_name(file), "phase": "prepare", "total": 0, "done": 0, "percent": -1,
            "startedAt": crate::now_ms(), "endedAt": 0, "tool": "", "reasonText": "", "tech": "",
        })),
        shown: AtomicBool::new(false),
    });
    core.extracts.lock().unwrap().insert(label.clone(), job.clone());
    open_window(app, core, &label, &job);
    // a small archive finishes at once: only show the window when it takes a moment
    {
        let (app, label, job) = (app.clone(), label.clone(), job.clone());
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(700)).await;
            reveal(&app, &label, &job);
        });
    }
    let tool_dir = core.setting_str("extractToolDir");
    let total = extract::list_total(file, password, &tool_dir).await;
    set(&job, |o| {
        o.insert("total".into(), json!(total));
        o.insert("phase".into(), json!("extract"));
    });
    push(app, &label, &job);
    let target = if dest.is_empty() { extract::dir_for(file) } else { dest.to_string() };
    let baseline = if !dest.is_empty() && Path::new(dest).exists() { extract::dir_size(Path::new(dest)).await } else { 0 };
    *job.dest.lock().unwrap() = target.clone();
    let poll = {
        let (app, label, job, target) = (app.clone(), label.clone(), job.clone(), target.clone());
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(800)).await;
                let got = extract::dir_size(Path::new(&target)).await.saturating_sub(baseline);
                set(&job, |o| {
                    o.insert("done".into(), json!(got));
                    let pct = if total > 0 { (got * 100 / total).min(99) as i64 } else { -1 };
                    o.insert("percent".into(), json!(pct));
                });
                push(&app, &label, &job);
            }
        })
    };
    let outcome = {
        let (app2, label2, job2) = (app.clone(), label.clone(), job.clone());
        let on_start = move |name: &str| {
            set(&job2, |o| {
                o.insert("tool".into(), json!(name));
            });
            push(&app2, &label2, &job2);
        };
        extract::extract(file, &target, password, &tool_dir, &job.cancel, &on_start).await
    };
    poll.abort();
    set(&job, |o| {
        o.insert("endedAt".into(), json!(crate::now_ms()));
    });
    let gone = app.get_webview_window(&label).is_none();
    let close = |app: &AppHandle| {
        if let Some(w) = app.get_webview_window(&label) {
            let _ = w.destroy();
        }
    };
    match outcome {
        Outcome::Ok { dir, with } => {
            let got = extract::dir_size(Path::new(&dir)).await.saturating_sub(baseline);
            set(&job, |o| {
                o.insert("phase".into(), json!("done"));
                o.insert("percent".into(), json!(100));
                o.insert("tool".into(), json!(with));
                o.insert("done".into(), json!(got));
            });
            *job.dest.lock().unwrap() = dir.clone();
            if gone || !job.shown.load(Ordering::SeqCst) {
                close(app); // it finished before anyone saw the window
                crate::notify::notify(app, core, crate::notify::say(core, "Đã giải nén", "Extracted"), &file_name(&dir));
            } else {
                push(app, &label, &job);
            }
            json!({ "ok": true, "dir": dir, "with": with })
        }
        Outcome::Canceled => {
            close(app);
            json!({ "ok": false, "canceled": true, "attempts": [] })
        }
        Outcome::Failed { error, attempts, reason } => {
            core.log(&format!(
                "extract failed for {}: {}",
                file_name(file),
                attempts.iter().map(|a| format!("{} ({}): {}", a.name, match a.code { Code::Num(n) => n.to_string(), Code::Other => "?".into() }, a.msg)).collect::<Vec<_>>().join(" | ")
            ));
            // an encrypted archive: the main window asks for the password (unless this was an automatic extraction)
            if reason == "password" && !auto {
                close(app);
            } else {
                let tech = attempts.iter().map(|a| format!("{} ({}): {}", a.name, match a.code { Code::Num(n) => n.to_string(), Code::Other => "?".into() }, a.msg)).collect::<Vec<_>>().join("\n");
                set(&job, |o| {
                    o.insert("phase".into(), json!("error"));
                    o.insert("reasonText".into(), json!(reason_text(reason)));
                    o.insert("tech".into(), json!(tech));
                });
                if gone {
                    let why = reason_text(reason);
                    crate::notify::notify(app, core, crate::notify::say(core, "Không giải nén được", "Could not extract"), &format!("{}: {}", file_name(file), why));
                } else {
                    reveal(app, &label, &job);
                    push(app, &label, &job);
                }
            }
            json!({ "ok": false, "error": error, "attempts": attempts_json(&attempts), "reason": reason })
        }
    }
}

/// Answer of `dl:extract` / `archive:extract` for the main window: a missing password is asked there, the rest is shown in the extraction window.
pub fn for_main_window(r: Value, password: &str) -> Value {
    if r.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        return r;
    }
    if r.get("reason").and_then(|v| v.as_str()) == Some("password") {
        return json!({ "ok": false, "needPassword": true, "wrongPassword": !password.is_empty(), "handled": true });
    }
    let mut r = r;
    if let Some(o) = r.as_object_mut() {
        o.insert("handled".into(), json!(true));
    }
    r
}

pub fn get(core: &Core, label: &str) -> Value {
    core.extracts.lock().unwrap().get(label).map(|j| j.state.lock().unwrap().clone()).unwrap_or(Value::Null)
}

pub fn cancel(core: &Core, label: &str) {
    if let Some(j) = core.extracts.lock().unwrap().get(label) {
        j.cancel.cancel();
    }
}

/// Folder button: the extracted folder when finished, else the archive in its folder. Returns (path, is_folder).
pub fn folder_target(core: &Core, label: &str) -> Option<(String, bool)> {
    let j = core.extracts.lock().unwrap().get(label).cloned()?;
    let done = j.state.lock().unwrap().get("phase").and_then(|p| p.as_str()) == Some("done");
    let dest = j.dest.lock().unwrap().clone();
    if done && !dest.is_empty() {
        Some((dest, true))
    } else {
        Some((j.file.clone(), false))
    }
}

pub fn auto_wanted(core: &Core, task: &Value) -> bool {
    let path = task.get("path").and_then(|p| p.as_str()).unwrap_or("");
    core.setting_bool("autoExtract") && !path.is_empty() && task.get("kind").and_then(|k| k.as_str()) == Some("file") && extract::is_archive(path)
}
