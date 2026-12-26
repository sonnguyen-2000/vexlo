//! "Refresh link": a failed download whose signed link expired waits here for a fresh capture of its page, which the
//! browser extension does in a background tab (port of the refresh part of `src/main/main.js`).
use crate::ipc::text;
use crate::Core;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub struct Want {
    pub page: String,
    pub kind: String,
    pub at: Instant,
    pub opened: bool,
    pub req: u64,
}

#[derive(Default)]
pub struct State {
    /// grows with every press of "Refresh link": the extension starts over for a page whose number went up
    pub req: u64,
    pub wanted: HashMap<String, Want>,
    /// last time the extension asked what to refresh
    pub ext_poll: Option<Instant>,
    /// "page|kind" -> (when, task id): a page can expose several links at once, only the first capture counts
    pub just: HashMap<String, (Instant, String)>,
    /// task id -> automatic attempts
    pub auto: HashMap<String, u32>,
}

pub fn strip_hash(u: &str) -> &str {
    u.split('#').next().unwrap_or("")
}

pub fn key(page: &str, kind: &str) -> String {
    format!("{}|{}", strip_hash(page), kind)
}

fn is_http(u: &str) -> bool {
    let l = u.to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://")
}

pub fn extension_alive(core: &Core) -> bool {
    core.refresh.lock().unwrap().ext_poll.map(|t| t.elapsed() < Duration::from_secs(15)).unwrap_or(false)
}

/// What the extension polls (`/api/refresh`): the pages to re-capture, one entry per page and kind.
pub fn pending(core: &Core) -> Value {
    let ids: Vec<String> = {
        let mut g = core.refresh.lock().unwrap();
        g.ext_poll = Some(Instant::now());
        g.wanted.keys().cloned().collect()
    };
    let failed: HashMap<String, bool> = ids.iter().map(|id| (id.clone(), core.manager.get(id).map(|t| text(&t, "status") == "error").unwrap_or(false))).collect();
    let mut g = core.refresh.lock().unwrap();
    let mut out: Vec<Value> = vec![];
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut order: Vec<&String> = ids.iter().collect();
    order.sort();
    for id in order {
        let (page, kind, at, opened, req) = match g.wanted.get(id) {
            Some(w) => (w.page.clone(), w.kind.clone(), w.at, w.opened, w.req),
            None => continue,
        };
        if !failed.get(id).copied().unwrap_or(false) || at.elapsed() > Duration::from_secs(30 * 60) {
            g.wanted.remove(id);
            continue;
        }
        let k = key(&page, &kind); // many files of one page need only one visit
        if let Some(&i) = seen.get(&k) {
            let cur = out[i].get("req").and_then(|r| r.as_u64()).unwrap_or(0);
            out[i]["req"] = json!(cur.max(req));
            continue;
        }
        seen.insert(k, out.len());
        out.push(json!({ "page": page, "kind": kind, "opened": opened, "req": req }));
    }
    Value::Array(out)
}

/// A capture of `page` arrived: the first waiting task of that page (all of them stop waiting).
pub fn take(core: &Core, page: &str) -> String {
    let mut g = core.refresh.lock().unwrap();
    let mut hit: Vec<String> = g.wanted.iter().filter(|(_, w)| strip_hash(&w.page) == strip_hash(page)).map(|(id, _)| id.clone()).collect();
    hit.sort();
    for id in &hit {
        g.wanted.remove(id);
    }
    hit.into_iter().next().unwrap_or_default()
}

/// Ask for a fresh link for a failed download. Returns false when there is nothing to refresh from.
pub fn request(core: &Core, id: &str, auto: bool) -> bool {
    let t = match core.manager.get(id) {
        Some(t) => t,
        None => return false,
    };
    let page = t.get("meta").map(|m| text(m, "page")).unwrap_or_default();
    let st = text(&t, "status");
    let path = text(&t, "path");
    // a finished download whose file was deleted can be fetched again the same way
    let gone = st == "done" && !path.is_empty() && !std::path::Path::new(&path).exists();
    if (st != "error" && !gone) || page.is_empty() || !is_http(&page) {
        return false;
    }
    let mut g = core.refresh.lock().unwrap();
    if auto && g.wanted.contains_key(id) {
        return true;
    }
    g.req += 1;
    let req = g.req;
    g.wanted.insert(id.to_string(), Want { page, kind: text(&t, "kind"), at: Instant::now(), opened: false, req });
    true
}

/// "HTTP 401/403/410" or the app's own "expired" text
fn is_auth_error(e: &str) -> bool {
    if e.contains("hết hạn") {
        return true;
    }
    let mut rest = e;
    while let Some(i) = rest.find("HTTP ") {
        let after = &rest[i + 5..];
        for code in ["401", "403", "410"] {
            if let Some(tail) = after.strip_prefix(code) {
                if !tail.chars().next().map(|c| c.is_alphanumeric() || c == '_').unwrap_or(false) {
                    return true;
                }
            }
        }
        rest = after;
    }
    false
}

/// A link that stopped working in the middle of a download: ask for a fresh one by itself, twice at most.
pub fn maybe_auto(core: &Core, task: &Value) {
    if text(task, "status") != "error" || !is_auth_error(&text(task, "error")) {
        return;
    }
    let id = text(task, "id");
    let n = core.refresh.lock().unwrap().auto.get(&id).copied().unwrap_or(0);
    if n >= 2 || !extension_alive(core) {
        return; // never pops a window up on its own: only with the extension in the background
    }
    if request(core, &id, true) {
        core.refresh.lock().unwrap().auto.insert(id.clone(), n + 1);
        core.log(&format!("{}: link expired, fetching a new one ({}/2)", text(task, "filename"), n + 1));
    }
}

/// `dl:refresh`
pub fn press(core: &Core, ids: &[String]) -> Value {
    let mut n = 0;
    let mut kept = 0;
    for id in ids {
        if request(core, id, false) {
            n += 1;
            core.refresh.lock().unwrap().auto.remove(id);
        } else if core.manager.get(id).map(|t| text(&t, "status") == "done").unwrap_or(false) {
            kept += 1; // finished and the file is still there: nothing to fetch again
        }
    }
    json!({ "n": n, "kept": kept, "waiting": n > 0 && !extension_alive(core) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_errors_are_recognised() {
        assert!(is_auth_error("HTTP 403 Forbidden"));
        assert!(is_auth_error("Link đã hết hạn"));
        assert!(is_auth_error("x HTTP 410"));
        assert!(!is_auth_error("HTTP 4030"));
        assert!(!is_auth_error("HTTP 404"));
    }

    #[test]
    fn keys_ignore_the_hash() {
        assert_eq!(key("https://a/b#x", "file"), "https://a/b|file");
    }
}
