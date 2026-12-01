//! Unpacking archives (port of `extractArchive`, `listTotal`, `dirSize` and the listing handler of `src/main/main.js`).
//! The choice of program and the reading of its output live in `vexlo_core::archive`; this file only starts the programs.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;
use vexlo_core::archive::{self, Attempt, Cmd, Code, Machine};

/// Asks a running extraction to stop (the program is killed).
#[derive(Default)]
pub struct Cancel {
    flag: AtomicBool,
    wake: Notify,
}

impl Cancel {
    pub fn new() -> Arc<Cancel> {
        Arc::new(Cancel::default())
    }
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

pub enum Outcome {
    Ok { dir: String, with: String },
    Canceled,
    Failed { error: String, attempts: Vec<Attempt>, reason: &'static str },
}

fn with_machine<T>(tool_dir: &str, f: impl FnOnce(&Machine) -> T) -> T {
    let mut env = HashMap::new();
    for k in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "SystemRoot"] {
        if let Ok(v) = std::env::var(k) {
            env.insert(k.to_string(), v);
        }
    }
    let exists = |p: &str| Path::new(p).exists();
    f(&Machine { windows: cfg!(windows), env: &env, exists: &exists, tool_dir })
}

pub fn is_archive(file: &str) -> bool {
    archive::is_archive(file)
}

/// A folder `Name` (or `Name (1)`...) for unpacking `file` inside `base`.
pub fn dir_in(file: &str, base: &Path) -> String {
    archive::extract_dir_in(file, base).to_string_lossy().to_string()
}

pub fn dir_for(file: &str) -> String {
    archive::extract_dir_for(file).to_string_lossy().to_string()
}

struct Ran {
    code: Option<i32>,
    stdout: String,
    stderr: String,
    spawn_error: String,
}

async fn run_program(c: &Cmd, limit: Duration, cancel: Option<&Cancel>) -> Result<Ran, ()> {
    let mut cmd = tokio::process::Command::new(&c.exe);
    cmd.args(&c.args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // no console window
    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Ok(Ran { code: None, stdout: String::new(), stderr: String::new(), spawn_error: e.to_string() }),
    };
    let waiting = tokio::time::timeout(limit, child.wait_with_output());
    let out = match cancel {
        Some(c) => tokio::select! {
            r = waiting => r,
            _ = c.wake.notified() => return Err(()), // dropping the future kills the program
        },
        None => waiting.await,
    };
    Ok(match out {
        Ok(Ok(o)) => Ran {
            code: o.status.code(),
            stdout: String::from_utf8_lossy(&o.stdout).to_string(),
            stderr: String::from_utf8_lossy(&o.stderr).to_string(),
            spawn_error: String::new(),
        },
        Ok(Err(e)) => Ran { code: None, stdout: String::new(), stderr: String::new(), spawn_error: e.to_string() },
        Err(_) => Ran { code: None, stdout: String::new(), stderr: String::new(), spawn_error: "timed out".into() },
    })
}

/// Exit code 1 of WinRAR / 7-Zip is only a warning (for example one file could not be set to its original date).
fn succeeded(r: &Ran, name: &str) -> bool {
    r.spawn_error.is_empty() && (r.code == Some(0) || (r.code == Some(1) && name != "tar"))
}

fn failure_line(r: &Ran) -> String {
    let text = if !r.stderr.is_empty() { &r.stderr } else if !r.stdout.is_empty() { &r.stdout } else { &r.spawn_error };
    let lines: Vec<&str> = text.split('\n').map(|x| x.trim()).filter(|x| !x.is_empty()).collect();
    let hit = lines.iter().find(|l| {
        let l = l.to_lowercase();
        ["error", "cannot", "can't", "unable", "fail", "password", "crc", "corrupt", "unexpected", "not "].iter().any(|w| l.contains(w))
    });
    let line = hit.or(lines.first()).map(|s| s.to_string()).unwrap_or_else(|| r.spawn_error.clone());
    line.chars().take(200).collect()
}

fn attempt(c: &Cmd, r: &Ran) -> Attempt {
    Attempt { name: c.name.clone(), code: r.code.map(|n| Code::Num(n as i64)).unwrap_or(Code::Other), msg: failure_line(r) }
}

/// Bytes inside a folder (what has been extracted so far). Capped for huge trees.
pub async fn dir_size(root: &Path) -> u64 {
    let mut total = 0u64;
    let mut seen = 0usize;
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        if seen >= 200_000 {
            break;
        }
        let mut rd = match tokio::fs::read_dir(&d).await {
            Ok(r) => r,
            Err(_) => continue,
        };
        while let Ok(Some(e)) = rd.next_entry().await {
            seen += 1;
            match e.file_type().await {
                Ok(t) if t.is_dir() => stack.push(e.path()),
                Ok(_) => {
                    if let Ok(m) = e.metadata().await {
                        total += m.len();
                    }
                }
                Err(_) => {}
            }
        }
    }
    total
}

/// Total unpacked size from the archive's listing (0 when the tools cannot tell).
pub async fn list_total(file: &str, password: &str, tool_dir: &str) -> u64 {
    let c = match with_machine(tool_dir, |m| archive::list_command(file, m, password)) {
        Some(c) => c,
        None => return 0,
    };
    match run_program(&c, Duration::from_secs(90), None).await {
        Ok(r) if succeeded(&r, &c.name) => archive::parse_listed_total(&c.name, &r.stdout),
        _ => 0,
    }
}

/// Unpack `file` into `dest`. `on_start` is told which program runs.
pub async fn extract(file: &str, dest: &str, password: &str, tool_dir: &str, cancel: &Cancel, on_start: &(dyn Fn(&str) + Send + Sync)) -> Outcome {
    let existed = Path::new(dest).exists(); // a folder the user pointed at is never deleted, only one we made
    let cleanup = || {
        if !existed {
            let _ = std::fs::remove_dir_all(dest);
        }
    };
    if let Err(e) = std::fs::create_dir_all(dest) {
        return Outcome::Failed { error: e.to_string(), attempts: vec![], reason: "unknown" };
    }
    let cmds = with_machine(tool_dir, |m| archive::extract_commands(file, dest, m, password));
    let mut attempts: Vec<Attempt> = vec![];
    for c in cmds {
        if cancel.is_cancelled() {
            cleanup();
            return Outcome::Canceled;
        }
        on_start(&c.name);
        let r = match run_program(&c, Duration::from_secs(3600), Some(cancel)).await {
            Ok(r) => r,
            Err(()) => {
                cleanup();
                return Outcome::Canceled;
            }
        };
        if succeeded(&r, &c.name) {
            return Outcome::Ok { dir: dest.to_string(), with: c.name };
        }
        attempts.push(attempt(&c, &r));
    }
    if cancel.is_cancelled() {
        cleanup();
        return Outcome::Canceled;
    }
    cleanup(); // the folder is new and ours: remove the leftovers of a failed try
    let error = attempts.first().map(|a| a.msg.clone()).unwrap_or_default();
    let reason = archive::explain_extract_failure(&attempts);
    Outcome::Failed { error, attempts, reason }
}

/// What is inside an archive: names and sizes (answer of `archive:list`).
pub async fn list_entries(file: &str, password: &str, tool_dir: &str) -> Value {
    let c = match with_machine(tool_dir, |m| archive::entries_command(file, m, password)) {
        Some(c) => c,
        None => return json!({ "ok": false, "reason": "password", "needPassword": true }),
    };
    let r = match run_program(&c, Duration::from_secs(90), None).await {
        Ok(r) => r,
        Err(()) => return json!({ "ok": false, "reason": "unknown" }),
    };
    if !succeeded(&r, &c.name) {
        let reason = archive::explain_extract_failure(&[attempt(&c, &r)]);
        return json!({ "ok": false, "reason": reason, "needPassword": reason == "password", "wrongPassword": reason == "password" && !password.is_empty() });
    }
    let all = archive::parse_listed_entries(&c.name, &r.stdout);
    let files = all.iter().filter(|x| !x.dir).count();
    let total: u64 = all.iter().filter(|x| !x.dir).map(|x| x.size).sum();
    let shown: Vec<Value> = all.iter().take(1000).map(|x| json!({ "name": x.name, "size": x.size, "dir": x.dir })).collect();
    let default_dir = Path::new(file).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    let sub = Path::new(&dir_for(file)).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    json!({
        "ok": true, "tool": c.name, "count": files, "folders": all.len() - files, "total": total, "sizes": c.name != "tar",
        "encrypted": all.iter().any(|x| x.encrypted), "entries": shown, "more": all.len().saturating_sub(shown.len()),
        "defaultDir": default_dir, "subName": sub,
    })
}
