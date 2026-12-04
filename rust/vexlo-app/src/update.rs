//! Updates: the newest release of the project on GitHub carries `latest.yml` and `Vexlo-Setup-<version>.exe`
//! (the same files the Electron updater reads). The installer is downloaded, checked with its SHA-512, and run silently.
use crate::notify::{notify, say};
use crate::{Core, VERSION};
use serde_json::{json, Value};
use sha2::{Digest, Sha512};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

const BASE: &str = "https://github.com/sonnguyen-2000/vexlo/releases/latest/download/";

pub struct UpdState {
    /// `{state, version, message}`: idle | checking | downloading | ready | latest | error
    pub status: Value,
    pub installer: Option<PathBuf>,
    pub installing: bool,
    pub waiting: bool,
    /// `{from, to}` when this run is the first one after an update
    pub just: Value,
}

impl Default for UpdState {
    fn default() -> Self {
        UpdState { status: json!({ "state": "idle", "version": "", "message": "" }), installer: None, installing: false, waiting: false, just: Value::Null }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Latest {
    pub version: String,
    pub path: String,
    pub sha512: String,
}

/// The few top-level keys of `latest.yml` that matter.
pub fn parse_latest(text: &str) -> Option<Latest> {
    let (mut version, mut path, mut sha) = (String::new(), String::new(), String::new());
    for line in text.lines() {
        if line.starts_with(' ') || line.starts_with('-') {
            continue; // only the top level: the `files:` list repeats url and hash
        }
        if let Some((k, v)) = line.split_once(':') {
            let v = v.trim().trim_matches(|c| c == '\'' || c == '"').to_string();
            match k.trim() {
                "version" => version = v,
                "path" => path = v,
                "sha512" => sha = v,
                _ => {}
            }
        }
    }
    if version.is_empty() || path.is_empty() || sha.is_empty() || path.contains('/') || path.contains('\\') {
        return None;
    }
    Some(Latest { version, path, sha512: sha })
}

fn parts(v: &str) -> Vec<u64> {
    v.split('-').next().unwrap_or("").split('.').map(|p| p.trim().parse().unwrap_or(0)).collect()
}

/// Is `a` a higher version than `b` (1.10.0 > 1.9.0; a pre-release suffix is ignored)?
pub fn newer(a: &str, b: &str) -> bool {
    let (x, y) = (parts(a), parts(b));
    for i in 0..x.len().max(y.len()) {
        let (p, q) = (x.get(i).copied().unwrap_or(0), y.get(i).copied().unwrap_or(0));
        if p != q {
            return p > q;
        }
    }
    false
}

pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

pub fn status(core: &Core) -> Value {
    core.upd.lock().unwrap().status.clone()
}

fn set(app: &AppHandle, core: &Core, state: &str, version: Option<&str>, message: &str) {
    let st = {
        let mut g = core.upd.lock().unwrap();
        let v = version.map(|v| v.to_string()).unwrap_or_else(|| g.status.get("version").and_then(|v| v.as_str()).unwrap_or("").to_string());
        g.status = json!({ "state": state, "version": v, "message": message });
        g.status.clone()
    };
    let _ = app.emit("update:status", st);
}

/// After a restart caused by an update: remember it once so the window can say "updated to x".
pub fn read_just_updated(core: &Core) {
    let f = core.data_dir.join("updated.json");
    if let Ok(t) = std::fs::read_to_string(&f) {
        let _ = std::fs::remove_file(&f);
        if let Ok(j) = serde_json::from_str::<Value>(&t) {
            if j.get("to").and_then(|v| v.as_str()) == Some(VERSION) {
                core.upd.lock().unwrap().just = j;
            }
        }
    }
}

pub fn just_updated(core: &Core) -> Value {
    core.upd.lock().unwrap().just.clone()
}

async fn download(app: &AppHandle, core: &Core, latest: &Latest) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("VexloUpdate");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(&latest.path);
    let mut res = core.manager.client().get(format!("{}{}", BASE, latest.path)).header("user-agent", "Vexlo").send().await.map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(format!("HTTP {}", res.status().as_u16()));
    }
    let total = res.content_length().unwrap_or(0);
    let mut out = std::fs::File::create(&file).map_err(|e| e.to_string())?;
    let mut hash = Sha512::new();
    let (mut got, mut shown) = (0u64, -1i64);
    while let Some(chunk) = res.chunk().await.map_err(|e| e.to_string())? {
        hash.update(&chunk);
        out.write_all(&chunk).map_err(|e| e.to_string())?;
        got += chunk.len() as u64;
        let pct = if total > 0 { (got * 100 / total) as i64 } else { 0 };
        if pct != shown {
            shown = pct;
            set(app, core, "downloading", Some(&latest.version), &pct.to_string());
        }
    }
    drop(out);
    if base64(&hash.finalize()) != latest.sha512 {
        let _ = std::fs::remove_file(&file);
        return Err(say(core, "Bản cập nhật tải về không khớp mã kiểm tra, đã bỏ.", "The downloaded update does not match its checksum and was discarded.").to_string());
    }
    Ok(file)
}

/// "Check for updates": answers with the final state (latest / ready / error).
pub async fn check(app: &AppHandle, core: &Arc<Core>) -> Value {
    if core.upd.lock().unwrap().installing {
        return status(core);
    }
    set(app, core, "checking", None, "");
    let fetch = async {
        let res = core.manager.client().get(format!("{}latest.yml", BASE)).header("user-agent", "Vexlo").send().await.map_err(|e| e.to_string())?;
        if !res.status().is_success() {
            return Err(format!("HTTP {}", res.status().as_u16()));
        }
        res.text().await.map_err(|e| e.to_string())
    };
    let text = match tokio::time::timeout(Duration::from_secs(40), fetch).await {
        Ok(Ok(t)) => t,
        Ok(Err(e)) => {
            core.log(&format!("update check failed: {}", e));
            set(app, core, "error", None, &e);
            return status(core);
        }
        Err(_) => {
            core.log("update check timed out");
            set(app, core, "error", None, "timeout");
            return status(core);
        }
    };
    let latest = match parse_latest(&text) {
        Some(l) => l,
        None => {
            set(app, core, "error", None, say(core, "Không đọc được thông tin cập nhật.", "The update information could not be read."));
            return status(core);
        }
    };
    if !newer(&latest.version, VERSION) {
        set(app, core, "latest", Some(&latest.version), "");
        return status(core);
    }
    core.log(&format!("update available: {}", latest.version));
    set(app, core, "downloading", Some(&latest.version), "0");
    match download(app, core, &latest).await {
        Ok(file) => {
            core.upd.lock().unwrap().installer = Some(file);
            set(app, core, "ready", Some(&latest.version), "");
            core.log(&format!("update downloaded: {}", latest.version));
            if core.setting_bool("autoUpdate") {
                install_when_idle(app, core);
            }
        }
        Err(e) => {
            core.log(&format!("update download failed: {}", e));
            set(app, core, "error", Some(&latest.version), &e);
        }
    }
    status(core)
}

fn busy(core: &Core) -> bool {
    core.manager.list().iter().any(|t| matches!(t.get("status").and_then(|s| s.as_str()), Some("downloading") | Some("queued")))
}

/// Waits until nothing is downloading (a restart would interrupt it), then installs. Checks every 15 s.
pub fn install_when_idle(app: &AppHandle, core: &Arc<Core>) {
    {
        let mut g = core.upd.lock().unwrap();
        if g.waiting || g.installing {
            return;
        }
        g.waiting = true;
    }
    let (app, core) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        while busy(&core) {
            tokio::time::sleep(Duration::from_secs(15)).await;
        }
        core.upd.lock().unwrap().waiting = false;
        apply(&app, &core).await;
    });
}

/// Tell the user, stop the engine cleanly, run the installer silently (it starts Vexlo again when it is done).
pub async fn apply(app: &AppHandle, core: &Arc<Core>) {
    let (file, version) = {
        let mut g = core.upd.lock().unwrap();
        let ready = g.status.get("state").and_then(|s| s.as_str()) == Some("ready");
        match (&g.installer, ready, g.installing) {
            (Some(f), true, false) => {
                let r = (f.clone(), g.status.get("version").and_then(|v| v.as_str()).unwrap_or("").to_string());
                g.installing = true;
                r
            }
            _ => return,
        }
    };
    core.log(&format!("installing {}", version));
    let _ = std::fs::write(core.data_dir.join("updated.json"), json!({ "from": VERSION, "to": version }).to_string());
    let _ = app.emit("update:restarting", json!({ "version": version }));
    notify(
        app,
        core,
        say(core, "Vexlo đang cập nhật", "Vexlo is updating"),
        &format!("{} {}", say(core, "Đang cập nhật lên bản", "Updating to version"), version),
    );
    tokio::time::sleep(Duration::from_secs(4)).await; // time to read the message
    core.manager.shutdown().await;
    let old = core.api.lock().unwrap().take();
    if let Some(a) = old {
        a.close().await;
    }
    core.quitting.store(true, std::sync::atomic::Ordering::SeqCst);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP: the installer outlives this program
        let started = std::process::Command::new(&file).args(["/S", "/UPDATE"]).creation_flags(0x0000_0208).spawn();
        if started.is_err() {
            core.log("the installer could not be started");
            core.quitting.store(false, std::sync::atomic::Ordering::SeqCst);
            core.upd.lock().unwrap().installing = false;
            set(app, core, "error", Some(&version), say(core, "Không chạy được trình cài đặt.", "The installer could not be started."));
            return;
        }
    }
    #[cfg(not(windows))]
    let _ = &file;
    app.exit(0);
}

/// A check shortly after start and then every six hours, while "automatic updates" is on.
pub fn start(app: AppHandle, core: Arc<Core>) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(30)).await;
        loop {
            if core.setting_bool("autoUpdate") {
                check(&app, &core).await;
            }
            tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_top_level_of_latest_yml() {
        let y = "version: 0.2.1\nfiles:\n  - url: Vexlo-Setup-0.2.1.exe\n    sha512: AAA\n    size: 10\npath: Vexlo-Setup-0.2.1.exe\nsha512: BBB\nreleaseDate: '2026-12-04T00:00:00.000Z'\n";
        let l = parse_latest(y).unwrap();
        assert_eq!(l, Latest { version: "0.2.1".into(), path: "Vexlo-Setup-0.2.1.exe".into(), sha512: "BBB".into() });
        assert!(parse_latest("version: 1\npath: ../x.exe\nsha512: A\n").is_none());
        assert!(parse_latest("nothing").is_none());
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("0.2.0", "0.1.64"));
        assert!(newer("1.10.0", "1.9.9"));
        assert!(!newer("0.2.0", "0.2.0"));
        assert!(!newer("0.1.9", "0.2.0"));
        assert!(newer("0.2.1-beta", "0.2.0"));
    }

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
