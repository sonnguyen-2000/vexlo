//! "When everything is finished" (shut down / sleep / hibernate / close, with a one-minute countdown window) and the
//! automatic retry of downloads that failed because the network dropped (port of the same parts of `src/main/main.js`).
use crate::Core;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager as _, WebviewUrl, WebviewWindowBuilder, WindowEvent};

const ACTIONS: [&str; 5] = ["none", "shutdown", "sleep", "hibernate", "exit"];
const COUNTDOWN: &str = "countdown";
/// seconds between automatic retries; after the last one the error stays visible
const RETRY_DELAYS: [u64; 8] = [15, 30, 60, 120, 300, 300, 600, 600];

pub struct AfterState {
    pub action: String,
    /// downloads that finished since it was chosen (choosing it while idle must not fire at once)
    pub armed: u32,
    /// a check is waiting for the last file to really be the last
    pub waiting: bool,
    /// bumped to cancel a waiting check
    pub gen: u64,
    pub acting: bool,
}

impl Default for AfterState {
    fn default() -> Self {
        AfterState { action: "none".into(), armed: 0, waiting: false, gen: 0, acting: false }
    }
}

#[derive(Default)]
pub struct RetryState {
    pub tries: HashMap<String, (u32, bool)>,
}

pub fn get(core: &Core) -> Value {
    json!(core.after.lock().unwrap().action)
}

pub fn set(app: &AppHandle, core: &Core, v: &str) -> Value {
    let action = if ACTIONS.contains(&v) { v } else { "none" };
    {
        let mut g = core.after.lock().unwrap();
        g.action = action.to_string();
        g.armed = 0;
        g.waiting = false;
        g.gen += 1;
    }
    let _ = app.emit("after:changed", action);
    json!(action)
}

fn busy(core: &Core) -> bool {
    core.manager.list().iter().any(|t| {
        let st = t.get("status").and_then(|s| s.as_str()).unwrap_or("");
        !t.get("pending").and_then(|p| p.as_bool()).unwrap_or(false) && (st == "downloading" || st == "queued")
    })
}

/// A download finished (`done`) or failed (`error`).
pub fn on_event(app: &AppHandle, core: &Arc<Core>, done: bool) {
    {
        let mut g = core.after.lock().unwrap();
        if g.action == "none" {
            return;
        }
        if done {
            g.armed += 1;
        }
    }
    check(app, core);
}

fn check(app: &AppHandle, core: &Arc<Core>) {
    let gen = {
        let mut g = core.after.lock().unwrap();
        if g.action == "none" || g.armed == 0 || app.get_webview_window(COUNTDOWN).is_some() {
            return;
        }
        if busy(core) {
            g.waiting = false;
            g.gen += 1;
            return;
        }
        if g.waiting {
            return;
        }
        g.waiting = true;
        g.gen += 1;
        g.gen
    };
    // wait a moment: the next queued file may be about to start, and that must not trigger the action
    let (app, core) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(4)).await;
        let go = {
            let mut g = core.after.lock().unwrap();
            if g.gen != gen {
                false
            } else {
                g.waiting = false;
                g.action != "none" && !busy(&core)
            }
        };
        if go {
            open_countdown(&app, &core);
        }
    });
}

fn open_countdown(app: &AppHandle, core: &Arc<Core>) {
    if app.get_webview_window(COUNTDOWN).is_some() {
        return;
    }
    core.after.lock().unwrap().acting = false;
    let url = WebviewUrl::App(format!("countdown.html?lang={}", core.lang()).into());
    let built = WebviewWindowBuilder::new(app, COUNTDOWN, url)
        .title("Vexlo")
        .inner_size(400.0, 170.0)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .always_on_top(true)
        .initialization_script(crate::BRIDGE)
        .build();
    match built {
        Ok(w) => {
            let (app, core) = (app.clone(), core.clone());
            w.on_window_event(move |ev| {
                if let WindowEvent::Destroyed = ev {
                    // closing the window is cancelling
                    let acting = core.after.lock().unwrap().acting;
                    if !acting {
                        set(&app, &core, "none");
                    }
                }
            });
        }
        Err(_) => run_action(app, core),
    }
}

/// `after:countdown`: only the countdown window itself may ask.
pub fn countdown(core: &Core, label: &str) -> Value {
    if label == COUNTDOWN {
        json!({ "action": core.after.lock().unwrap().action, "seconds": 60 })
    } else {
        Value::Null
    }
}

pub fn cancel(app: &AppHandle, core: &Core, label: &str) {
    if label == COUNTDOWN {
        core.after.lock().unwrap().acting = true; // closing below must not run set() a second time
        set(app, core, "none");
        if let Some(w) = app.get_webview_window(COUNTDOWN) {
            let _ = w.close();
        }
    }
}

pub fn now(app: &AppHandle, core: &Arc<Core>, label: &str) {
    if label == COUNTDOWN {
        run_action(app, core);
    }
}

fn run_action(app: &AppHandle, core: &Arc<Core>) {
    let action = {
        let mut g = core.after.lock().unwrap();
        g.acting = true;
        g.action.clone()
    };
    if let Some(w) = app.get_webview_window(COUNTDOWN) {
        let _ = w.close();
    }
    set(app, core, "none");
    if action == "exit" {
        core.quitting.store(true, std::sync::atomic::Ordering::SeqCst);
        app.exit(0);
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let (prog, args): (&str, Vec<&str>) = match action.as_str() {
            "shutdown" => ("shutdown", vec!["/s", "/t", "5"]),
            "hibernate" => ("shutdown", vec!["/h"]),
            "sleep" => ("rundll32.exe", vec!["powrprof.dll,SetSuspendState", "0", "1", "0"]),
            _ => return,
        };
        let _ = std::process::Command::new(prog).args(args).creation_flags(0x0800_0000).spawn();
    }
}

// ---------------------------------------------------------------- automatic retry

/// Errors that come from the network (and servers that are only busy), not from the file or the user.
pub fn is_transient(e: &str) -> bool {
    let l = e.to_lowercase();
    const WORDS: [&str; 22] = [
        "enotfound", "econnreset", "econnrefused", "econnaborted", "etimedout", "eai_again", "enetunreach", "enetdown", "ehostunreach", "epipe",
        "socket hang up", "timeout", "timed out", "ngắt sớm", "dns error", "error sending request", "connection reset", "connection refused",
        "connection closed", "connection aborted", "broken pipe", "error trying to connect",
    ];
    if WORDS.iter().any(|w| l.contains(w)) || l.contains("mất kết nối mạng") || l.contains("incomplete message") {
        return true;
    }
    let mut rest = e;
    while let Some(i) = rest.find("HTTP ") {
        let after = &rest[i + 5..];
        let digits: String = after.chars().take(3).collect();
        let next = after.chars().nth(3).map(|c| c.is_ascii_digit()).unwrap_or(false);
        if !next && (digits == "429" || digits == "408" || (digits.starts_with('5') && digits.len() == 3 && digits.chars().all(|c| c.is_ascii_digit()))) {
            return true;
        }
        rest = after;
    }
    false
}

async fn online() -> bool {
    for addr in ["1.1.1.1:443", "8.8.8.8:53"] {
        if let Ok(Ok(_)) = tokio::time::timeout(Duration::from_secs(3), tokio::net::TcpStream::connect(addr)).await {
            return true;
        }
    }
    false
}

/// A download failed: try again later, with growing waits, when the cause looks like a dropped network.
pub fn maybe_retry(core: &Arc<Core>, task: &Value) {
    let id = task.get("id").and_then(|i| i.as_str()).unwrap_or("").to_string();
    if id.is_empty() || task.get("status").and_then(|s| s.as_str()) != Some("error") || !is_transient(task.get("error").and_then(|e| e.as_str()).unwrap_or("")) {
        return;
    }
    let (n, armed) = core.retry.lock().unwrap().tries.get(&id).copied().unwrap_or((0, false));
    if armed || n as usize >= RETRY_DELAYS.len() {
        return;
    }
    core.retry.lock().unwrap().tries.insert(id.clone(), (n, true));
    let core = core.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(RETRY_DELAYS[n as usize])).await;
        loop {
            let still_failed = core.manager.get(&id).map(|t| t.get("status").and_then(|s| s.as_str()) == Some("error")).unwrap_or(false);
            if !still_failed {
                core.retry.lock().unwrap().tries.insert(id.clone(), (n, false)); // paused, removed or recovered meanwhile
                return;
            }
            if online().await {
                break;
            }
            tokio::time::sleep(Duration::from_secs(10)).await; // still offline: look again soon without using up an attempt
        }
        core.retry.lock().unwrap().tries.insert(id.clone(), (n + 1, false));
        core.manager.resume(&id);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_errors_are_retried_and_others_are_not() {
        assert!(is_transient("error sending request for url (https://x)"));
        assert!(is_transient("HTTP 503 Service Unavailable"));
        assert!(is_transient("HTTP 429"));
        assert!(is_transient("Mất kết nối mạng (timeout) khi tải video."));
        assert!(!is_transient("HTTP 404 Not Found"));
        assert!(!is_transient("HTTP 5000"));
        assert!(!is_transient("Ổ đĩa đã đầy."));
    }
}
