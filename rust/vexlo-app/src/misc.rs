//! The smaller channels: file hash, virus scan, export / import of the list, bug-report file, repair, release notes.
use crate::ipc::{category_dir, task_field, text};
use crate::notify::say;
use crate::{Core, VERSION};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::Arc;
use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_opener::OpenerExt;
use vexlo_core::dupes::{find_duplicate, Duplicate, Query};
use vexlo_core::queue::detect_kind;

fn file_name(p: &str) -> String {
    p.rsplit(|c| c == '/' || c == '\\').next().unwrap_or(p).to_string()
}

fn sha256_of(file: &str) -> String {
    use std::io::Read;
    let mut f = match std::fs::File::open(file) {
        Ok(f) => f,
        Err(_) => return String::new(),
    };
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => h.update(&buf[..n]),
            Err(_) => return String::new(),
        }
    }
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// Show a message with one close button.
async fn message(app: &AppHandle, title: &str, text: String, warn: bool, close: &str) {
    let (app, title, close) = (app.clone(), title.to_string(), close.to_string());
    let _ = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .message(text)
            .title(title)
            .kind(if warn { MessageDialogKind::Warning } else { MessageDialogKind::Info })
            .buttons(MessageDialogButtons::OkCustom(close))
            .blocking_show()
    })
    .await;
}

/// `dl:hash`: SHA-256 of the finished file, copied to the clipboard and compared with a code the user copied before.
pub async fn hash(app: &AppHandle, core: &Core, id: &str) -> Value {
    let file = task_field(core, id, "path");
    if file.is_empty() || !Path::new(&file).exists() {
        return json!(false);
    }
    let expected = app.clipboard().read_text().map(|t| t.trim().to_lowercase()).ok().filter(|t| is_sha256(t)).unwrap_or_default();
    let f2 = file.clone();
    let hex = tauri::async_runtime::spawn_blocking(move || sha256_of(&f2)).await.unwrap_or_default();
    if hex.is_empty() {
        return json!(false);
    }
    let _ = app.clipboard().write_text(hex.clone());
    let verdict = if expected.is_empty() {
        say(core, "Mã đã được chép vào clipboard. Muốn so khớp, hãy sao chép mã gốc của nhà phát hành rồi chọn lại mục này.", "The code was copied to the clipboard. To compare it, copy the publisher's code and choose this again.")
    } else if expected == hex {
        say(core, "Khớp với mã trong clipboard: tệp nguyên vẹn.", "Matches the code in the clipboard: the file is intact.")
    } else {
        say(core, "KHÔNG khớp với mã trong clipboard: tệp có thể bị lỗi hoặc bị thay đổi.", "Does NOT match the code in the clipboard: the file may be damaged or changed.")
    };
    let bad = !expected.is_empty() && expected != hex;
    message(app, "SHA-256", format!("{}\n\n{}\n\n{}", file_name(&file), hex, verdict), bad, say(core, "Đóng", "Close")).await;
    json!(true)
}

/// `dl:scan`: Windows Defender scans one file (exit code 0 = clean, 2 = something found).
pub async fn scan(app: &AppHandle, core: &Core, id: &str) -> Value {
    let file = task_field(core, id, "path");
    if file.is_empty() || !Path::new(&file).exists() {
        return json!({ "ok": false, "handled": false });
    }
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into());
    let exe = Path::new(&pf).join("Windows Defender").join("MpCmdRun.exe");
    let fail = |detail: String| {
        let (app, title, open, close, file) = (app.clone(), say(core, "Quét virus", "Virus scan"), say(core, "Mở thư mục chứa tệp", "Open the folder"), say(core, "Đóng", "Close"), file.clone());
        let msg = say(core, "Windows Defender không quét được tệp này", "Windows Defender could not scan this file");
        async move {
            let a2 = app.clone();
            let show = tauri::async_runtime::spawn_blocking(move || {
                a2.dialog()
                    .message(format!("{}\n\n{}", msg, detail))
                    .title(title)
                    .kind(MessageDialogKind::Info)
                    .buttons(MessageDialogButtons::OkCancelCustom(open.to_string(), close.to_string()))
                    .blocking_show()
            })
            .await
            .unwrap_or(false);
            if show {
                let _ = app.opener().reveal_item_in_dir(&file);
            }
            json!({ "ok": false, "handled": true })
        }
    };
    if !cfg!(windows) || !exe.exists() {
        return fail(say(core, "Không tìm thấy Windows Defender trên máy này. Hãy mở thư mục chứa tệp và quét bằng phần mềm diệt virus bạn đang dùng.", "Windows Defender was not found on this PC. Open the folder and scan the file with the antivirus you use.").to_string()).await;
    }
    let mut cmd = tokio::process::Command::new(&exe);
    cmd.args(["-Scan", "-ScanType", "3", "-File", &file, "-DisableRemediation"]).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let code = match tokio::time::timeout(std::time::Duration::from_secs(600), cmd.status()).await {
        Ok(Ok(s)) => s.code().unwrap_or(-1),
        _ => -1,
    };
    match code {
        0 => json!({ "ok": true, "clean": true }),
        2 => json!({ "ok": true, "clean": false }),
        c => {
            let d = format!(
                "{} ({})",
                say(core, "Windows Defender đang bị tắt hoặc không phản hồi. Hãy bật lại Windows Defender, hoặc mở thư mục chứa tệp và quét bằng phần mềm diệt virus bạn đang dùng.", "Windows Defender is off or not answering. Turn it on again, or open the folder and scan the file with the antivirus you use."),
                c
            );
            fail(d).await
        }
    }
}

async fn save_path(app: &AppHandle, name: &str, label: &str, ext: &'static str) -> Option<String> {
    let (app, name, label) = (app.clone(), name.to_string(), label.to_string());
    tauri::async_runtime::spawn_blocking(move || app.dialog().file().set_file_name(name).add_filter(label, &[ext]).blocking_save_file())
        .await
        .ok()
        .flatten()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().to_string())
}

/// `app:exportList`
pub async fn export_list(app: &AppHandle, core: &Core) -> Value {
    let items: Vec<Value> = core
        .manager
        .list()
        .iter()
        .filter(|t| !t.get("pending").and_then(|p| p.as_bool()).unwrap_or(false))
        .map(|t| json!({ "url": text(t, "url"), "filename": text(t, "filename"), "kind": text(t, "kind"), "page": t.get("meta").map(|m| text(m, "page")).unwrap_or_default(), "status": text(t, "status") }))
        .collect();
    if items.is_empty() {
        return json!({ "count": 0 });
    }
    let file = match save_path(app, "vexlo-downloads.json", "Vexlo list", "json").await {
        Some(f) => f,
        None => return json!({ "count": 0 }),
    };
    let body = serde_json::to_string_pretty(&json!({ "app": "vexlo", "version": VERSION, "items": items })).unwrap_or_default();
    if std::fs::write(&file, body).is_err() {
        return json!({ "count": 0 });
    }
    json!({ "count": items.len(), "file": file })
}

/// `app:importList`
pub async fn import_list(app: &AppHandle, core: &Arc<Core>) -> Value {
    let a2 = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || a2.dialog().file().add_filter("Vexlo list / text", &["json", "txt"]).blocking_pick_file()).await.ok().flatten();
    let file = match picked.and_then(|p| p.into_path().ok()) {
        Some(f) => f,
        None => return json!({ "canceled": true }),
    };
    let raw = match std::fs::read(&file) {
        Ok(b) => String::from_utf8_lossy(&b[..b.len().min(20 * 1024 * 1024)]).to_string(),
        Err(_) => return json!({ "added": 0, "skipped": 0, "total": 0, "error": true }),
    };
    let list = vexlo_net::import::parse_import_list(&raw);
    let (mut added, mut skipped) = (0, 0);
    for it in list.iter().take(2000) {
        let kind = detect_kind(&it.url, &it.kind);
        let dir = category_dir(core, if it.filename.is_empty() { &it.url } else { &it.filename }, kind);
        let tasks: Vec<_> = core.manager.list().iter().map(crate::external::dup_task).collect();
        let q = Query { url: it.url.clone(), filename: it.filename.clone(), dir: dir.clone(), page: it.page.clone(), title: String::new(), kind: Some(kind.to_string()) };
        if let Some(Duplicate::Active { .. }) = find_duplicate(&tasks, &q, &|p| Path::new(p).exists(), "") {
            skipped += 1;
            continue;
        }
        let mut item = serde_json::Map::new();
        item.insert("url".into(), json!(it.url));
        if !it.filename.is_empty() {
            item.insert("filename".into(), json!(it.filename));
        }
        item.insert("kind".into(), json!(kind));
        item.insert("dir".into(), json!(dir));
        let auto = core.setting_bool("categorize") && it.filename.is_empty();
        item.insert("autoBase".into(), json!(if auto { core.setting_str("downloadDir") } else { String::new() }));
        item.insert("connections".into(), json!(core.setting_i64("connections")));
        if !it.page.is_empty() {
            item.insert("meta".into(), json!({ "page": it.page }));
        }
        item.insert("start".into(), json!(true));
        match core.manager.add(&Value::Object(item)) {
            Ok(_) => added += 1,
            Err(_) => skipped += 1,
        }
    }
    json!({ "added": added, "skipped": skipped, "total": list.len() })
}

fn tail(path: &Path, n: usize, none: &str) -> Vec<String> {
    match std::fs::read_to_string(path) {
        Ok(t) => {
            let lines: Vec<&str> = t.split('\n').collect();
            lines[lines.len().saturating_sub(n)..].iter().map(|s| s.to_string()).collect()
        }
        Err(_) => vec![none.to_string()],
    }
}

/// `app:exportLog`: one text file for a bug report. No pairing code and no download links in it.
pub async fn export_log(app: &AppHandle, core: &Core) -> Value {
    let mut safe = core.settings.lock().unwrap().clone();
    if !text(&Value::Object(safe.clone()), "token").is_empty() {
        safe.insert("token".into(), json!("(set)"));
    }
    let api_ok = core.api.lock().unwrap().is_some() && core.api_error.lock().unwrap().is_empty();
    let mut lines: Vec<String> = vec![
        format!("Vexlo {} (Rust / Tauri)", VERSION),
        format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        format!("Browser connection: {}", if api_ok { format!("ready on port {}", core.setting_i64("port")) } else { format!("not ready {}", core.api_error.lock().unwrap()) }),
        String::new(),
        "== settings".into(),
        serde_json::to_string_pretty(&Value::Object(safe)).unwrap_or_default(),
        String::new(),
        "== downloads (status and error only)".into(),
    ];
    let mut counts = serde_json::Map::new();
    for t in core.manager.list() {
        let st = text(&t, "status");
        let n = counts.get(&st).and_then(|v| v.as_u64()).unwrap_or(0) + 1;
        counts.insert(st.clone(), json!(n));
        if st == "error" {
            lines.push(format!("error: {} ({})", text(&t, "error").chars().take(200).collect::<String>(), text(&t, "kind")));
        }
    }
    lines.push(format!("count by status: {}", Value::Object(counts)));
    lines.push(String::new());
    lines.push("== vexlo-rust.log (last 200 lines)".into());
    lines.extend(tail(&core.data_dir.join("vexlo-rust.log"), 200, "(no vexlo-rust.log)"));
    lines.push(String::new());
    lines.push("== native-host.log (browser extension asking the app to start, last 40 lines)".into());
    lines.extend(tail(&core.data_dir.join("native-host.log"), 40, "(no native-host.log: the extension never reached the app helper)"));
    let file = match save_path(app, &format!("vexlo-log-{}.txt", VERSION), "Text", "txt").await {
        Some(f) => f,
        None => return json!(""),
    };
    let _ = std::fs::write(&file, lines.join("\n"));
    json!(file)
}

/// `app:repair`: check the data files, the download folder, the browser connection and the browser helper.
pub async fn repair(core: &Core) -> Value {
    let mut lines: Vec<String> = vec![];
    for (name, vi, en) in [
        ("settings.json", "Tệp cài đặt bị hỏng: đã cất sang một bên và dùng cài đặt mặc định.", "The settings file was damaged: it was set aside and the defaults are used."),
        ("downloads.json", "Danh sách tải bị hỏng: đã cất sang một bên (bản sao vẫn nằm trong thư mục dữ liệu).", "The download list was damaged: it was set aside (the copy stays in the data folder)."),
    ] {
        let p = core.data_dir.join(name);
        if let Ok(t) = std::fs::read_to_string(&p) {
            if serde_json::from_str::<Value>(&t).is_err() {
                let _ = std::fs::rename(&p, core.data_dir.join(format!("{}.corrupt-{}", name, crate::now_ms())));
                lines.push(say(core, vi, en).to_string());
            }
        }
    }
    let dir = core.setting_str("downloadDir");
    if !dir.is_empty() && std::fs::create_dir_all(&dir).is_err() {
        lines.push(format!("{}: {}", say(core, "Thư mục tải không truy cập được", "The download folder cannot be reached"), dir));
    }
    let mut problems = lines.len();
    let api_ok = core.api.lock().unwrap().is_some() && core.api_error.lock().unwrap().is_empty();
    if api_ok {
        lines.push(format!("{} ({}).", say(core, "Kết nối với trình duyệt sẵn sàng", "The browser connection is ready"), core.setting_i64("port")));
    } else {
        lines.push(format!("{} {}", say(core, "Kết nối với trình duyệt chưa sẵn sàng:", "The browser connection is not ready:"), core.api_error.lock().unwrap()));
        problems += 1;
    }
    crate::native_reg::register(core); // writes the helper files and registry entries again
    lines.push(say(core, "Đã đăng ký lại cầu nối với trình duyệt.", "The browser helper was registered again.").to_string());
    lines.push(if problems > 0 {
        format!("{} {}", say(core, "Còn việc cần bạn xem ở trên:", "Things to look at above:"), problems)
    } else {
        say(core, "Mọi thứ đều ổn.", "Everything is fine.").to_string()
    });
    json!(lines)
}

/// `app:releaseNotes`
pub fn release_notes(app: &AppHandle) -> Value {
    let url = format!("https://github.com/sonnguyen-2000/vexlo/releases/tag/v{}", VERSION);
    let _ = app.opener().open_url(url, None::<&str>);
    json!(true)
}
