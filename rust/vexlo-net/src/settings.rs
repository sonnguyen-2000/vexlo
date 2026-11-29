//! The settings file (port of `DEFAULTS` / `clampSettings` of `src/main/main.js`): every value is brought into its allowed
//! range, unknown keys are dropped, a missing token is made up.
use serde_json::{json, Map, Value};
use vexlo_core::util::is_js_space;

pub fn defaults() -> Map<String, Value> {
    let v = json!({
        "downloadDir": "", "categorize": true, "maxConcurrent": 2, "connections": 8, "speedLimitKB": 0, "confirm": true,
        "closeToTray": true, "startWithOS": false, "startHidden": true, "notify": true, "port": 6877, "token": "", "deleteMode": "ask",
        "progressWindow": true, "progressFloat": true, "progressAutoClose": true, "progressOnError": "ask",
        "scheduleEnabled": false, "scheduleStart": "01:00", "scheduleStop": "", "scheduleDays": [0, 1, 2, 3, 4, 5, 6],
        "autoUpdate": true, "language": "auto", "theme": "system", "mediaCookies": "none", "clipboardWatch": false, "autoExtract": false,
        "extractToolDir": "", "proxyMode": "off", "proxyUrl": "",
        "limitWindowEnabled": false, "limitWindowFrom": "08:00", "limitWindowTo": "22:00", "limitWindowKB": 500,
    });
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

/// JavaScript `Number(v)` for the values a JSON file can hold.
fn number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN, // undefined
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => *b as u8 as f64,
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => vexlo_core::hls::js_number(s),
        Some(Value::Array(a)) if a.is_empty() => 0.0,
        Some(Value::Array(a)) if a.len() == 1 => number(a.first()),
        _ => f64::NAN,
    }
}

/// `!!v`
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn not_false(v: Option<&Value>) -> bool {
    v != Some(&Value::Bool(false))
}

/// `Math.min(hi, Math.max(lo, Math.round(Number(v))))`, or `d` when that is not a number.
fn int_in(v: Option<&Value>, lo: i64, hi: i64, d: i64) -> i64 {
    let x = number(v);
    if !x.is_finite() {
        return d;
    }
    let r = (x + 0.5).floor();
    r.max(lo as f64).min(hi as f64) as i64
}

fn one_of(v: Option<&Value>, allowed: &[&str], d: &str) -> String {
    match v {
        Some(Value::String(s)) if allowed.contains(&s.as_str()) => s.clone(),
        _ => d.to_string(),
    }
}

/// `/^([01]?\d|2[0-3]):[0-5]\d$/`
fn clock_ok(s: &str) -> bool {
    let (h, m) = match s.split_once(':') {
        Some(p) => p,
        None => return false,
    };
    let hb = h.as_bytes();
    let hour = match hb.len() {
        1 => hb[0].is_ascii_digit(),
        2 => (matches!(hb[0], b'0' | b'1') && hb[1].is_ascii_digit()) || (hb[0] == b'2' && (b'0'..=b'3').contains(&hb[1])),
        _ => false,
    };
    let mb = m.as_bytes();
    hour && mb.len() == 2 && (b'0'..=b'5').contains(&mb[0]) && mb[1].is_ascii_digit()
}

/// `String(v || '')` matched against the clock pattern; `fallback` when it does not match.
fn clock(v: Option<&Value>, fallback: &str) -> String {
    let text = match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) if truthy(v) => n.to_string(),
        Some(Value::Bool(true)) => "true".into(),
        _ => String::new(),
    };
    if clock_ok(&text) { text } else { fallback.to_string() }
}

fn trimmed(v: Option<&Value>, max: usize) -> String {
    match v {
        Some(Value::String(s)) => vexlo_core::grab::utf16_prefix(s.trim_matches(is_js_space), max),
        _ => String::new(),
    }
}

/// Bring a loaded or edited settings object into shape. `new_token` makes a token when there is none.
pub fn clamp(s: &Map<String, Value>, new_token: &dyn Fn() -> String) -> Map<String, Value> {
    let d = defaults();
    let di = |k: &str| d.get(k).and_then(|x| x.as_i64()).unwrap_or(0);
    let ds = |k: &str| d.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let g = |k: &str| s.get(k);
    let mut o = Map::new();
    let mut put = |k: &str, v: Value| {
        o.insert(k.to_string(), v);
    };
    put("downloadDir", json!(match g("downloadDir") { Some(Value::String(x)) => x.clone(), _ => String::new() }));
    put("categorize", json!(truthy(g("categorize"))));
    put("maxConcurrent", json!(int_in(g("maxConcurrent"), 1, 10, di("maxConcurrent"))));
    put("connections", json!(int_in(g("connections"), 1, 32, di("connections"))));
    put("speedLimitKB", json!(int_in(g("speedLimitKB"), 0, 10 * 1024 * 1024, 0)));
    put("confirm", json!(truthy(g("confirm"))));
    put("closeToTray", json!(truthy(g("closeToTray"))));
    put("startWithOS", json!(truthy(g("startWithOS"))));
    put("startHidden", json!(not_false(g("startHidden"))));
    put("notify", json!(truthy(g("notify"))));
    put("progressWindow", json!(not_false(g("progressWindow"))));
    put("language", json!(one_of(g("language"), &["auto", "vi", "en"], "auto")));
    put("theme", json!(one_of(g("theme"), &["system", "light", "dark"], "system")));
    put("mediaCookies", json!(one_of(g("mediaCookies"), &["none", "firefox", "chrome", "edge", "brave"], "none")));
    put("progressFloat", json!(not_false(g("progressFloat"))));
    put("progressAutoClose", json!(not_false(g("progressAutoClose"))));
    put("progressOnError", json!(one_of(g("progressOnError"), &["ask", "close", "keep"], "ask")));
    put("scheduleEnabled", json!(truthy(g("scheduleEnabled"))));
    put("scheduleStart", json!(clock(g("scheduleStart"), &ds("scheduleStart"))));
    put("scheduleStop", json!(clock(g("scheduleStop"), "")));
    let days = match g("scheduleDays") {
        Some(Value::Array(a)) => {
            let mut out: Vec<i64> = vec![];
            for x in a {
                let n = number(Some(x));
                if n.is_finite() && n.fract() == 0.0 && (0.0..=6.0).contains(&n) && !out.contains(&(n as i64)) {
                    out.push(n as i64);
                }
            }
            json!(out)
        }
        _ => d.get("scheduleDays").cloned().unwrap_or(json!([])),
    };
    put("scheduleDays", days);
    put("autoUpdate", json!(not_false(g("autoUpdate"))));
    put("clipboardWatch", json!(truthy(g("clipboardWatch"))));
    put("autoExtract", json!(truthy(g("autoExtract"))));
    put("extractToolDir", json!(trimmed(g("extractToolDir"), 500)));
    put("proxyMode", json!(one_of(g("proxyMode"), &["off", "system", "custom"], "off")));
    put("proxyUrl", json!(trimmed(g("proxyUrl"), 300)));
    put("limitWindowEnabled", json!(truthy(g("limitWindowEnabled"))));
    put("limitWindowFrom", json!(clock(g("limitWindowFrom"), &ds("limitWindowFrom"))));
    put("limitWindowTo", json!(clock(g("limitWindowTo"), &ds("limitWindowTo"))));
    put("limitWindowKB", json!(int_in(g("limitWindowKB"), 0, 10 * 1024 * 1024, di("limitWindowKB"))));
    put("deleteMode", json!(one_of(g("deleteMode"), &["ask", "list", "files"], "ask")));
    put("port", json!(int_in(g("port"), 1024, 65535, di("port"))));
    put("token", match g("token") {
        Some(Value::String(t)) if !t.is_empty() => json!(t),
        _ => json!(new_token()),
    });
    o
}

/// What a saved file turns into: the defaults and the user's download folder, with the saved values on top.
pub fn load(saved: Option<&Value>, downloads_dir: &str, new_token: &dyn Fn() -> String) -> Map<String, Value> {
    let mut m = defaults();
    m.insert("downloadDir".into(), json!(downloads_dir));
    if let Some(Value::Object(o)) = saved {
        for (k, v) in o {
            m.insert(k.clone(), v.clone());
        }
    }
    clamp(&m, new_token)
}

/// A random 24-hex-digit token (no crate needed: the standard library's hasher is seeded randomly for every instance).
pub fn random_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out.truncate(24);
    out
}

/// Where `limit` and the window rules read the speed now is decided by the shell; this is the setting file path helper.
pub fn file_in(data_dir: &std::path::Path) -> std::path::PathBuf {
    data_dir.join("settings.json")
}
