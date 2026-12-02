//! Lets the browser extension find this app: the native-messaging host (`vexlo-host.exe`, next to the app) is registered
//! for Firefox, Edge and Chrome (port of `registerNativeHost` of `src/main/main.js`). The extension asks the host for the
//! pairing code and, when the app is closed, to start it.
use crate::Core;

const NATIVE_NAME: &str = "dev.vexlo.host";
const EXT_ID: &str = "vexlo@local.app";
/// Edge / Chrome extension ids allowed to ask for the pairing code (the first is the unpacked build, fixed by its key).
const CHROMIUM_EXT_IDS: [&str; 1] = ["akbbekifmiapbocjcejgjdhdkciljhnj"];

/// The manifest the browsers read.
pub fn manifest(path: &str, chromium: bool) -> String {
    let mut m = serde_json::Map::new();
    m.insert("name".into(), NATIVE_NAME.into());
    m.insert("description".into(), "Vexlo pairing".into());
    m.insert("path".into(), path.into());
    m.insert("type".into(), "stdio".into());
    if chromium {
        let origins: Vec<String> = CHROMIUM_EXT_IDS.iter().map(|i| format!("chrome-extension://{}/", i)).collect();
        m.insert("allowed_origins".into(), serde_json::json!(origins));
    } else {
        m.insert("allowed_extensions".into(), serde_json::json!([EXT_ID]));
    }
    serde_json::to_string_pretty(&serde_json::Value::Object(m)).unwrap_or_default()
}

/// What the browser starts: it cannot pass arguments, so a small .cmd file does.
pub fn cmd_text(host: &str, settings: &str, app: &str) -> String {
    format!("@echo off\r\n\"{}\" \"{}\" \"{}\"\r\n", host, settings, app)
}

pub fn register(core: &Core) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let exe = match std::env::current_exe() {
            Ok(e) => e,
            Err(_) => return,
        };
        let host = exe.with_file_name("vexlo-host.exe");
        if !host.exists() {
            core.log("native host not registered: vexlo-host.exe is not next to the app");
            return;
        }
        let dir = core.data_dir.join("native");
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let settings = vexlo_net::settings::file_in(&core.data_dir);
        let cmd = dir.join("host.cmd");
        let ff = dir.join("host.json");
        let cr = dir.join("host-chromium.json");
        let ok = std::fs::write(&cmd, cmd_text(&host.to_string_lossy(), &settings.to_string_lossy(), &exe.to_string_lossy())).is_ok()
            && std::fs::write(&ff, manifest(&cmd.to_string_lossy(), false)).is_ok()
            && std::fs::write(&cr, manifest(&cmd.to_string_lossy(), true)).is_ok();
        if !ok {
            return;
        }
        let reg = |key: &str, file: &std::path::Path| {
            let _ = std::process::Command::new("reg")
                .args(["add", &format!("{}\\{}", key, NATIVE_NAME), "/ve", "/t", "REG_SZ", "/d", &file.to_string_lossy(), "/f"])
                .creation_flags(0x0800_0000)
                .output();
        };
        reg("HKCU\\Software\\Mozilla\\NativeMessagingHosts", &ff);
        reg("HKCU\\Software\\Microsoft\\Edge\\NativeMessagingHosts", &cr);
        reg("HKCU\\Software\\Google\\Chrome\\NativeMessagingHosts", &cr);
    }
    #[cfg(not(windows))]
    let _ = core;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firefox_and_chromium_manifests_differ_in_who_may_call() {
        let ff: serde_json::Value = serde_json::from_str(&manifest("C:\\x\\host.cmd", false)).unwrap();
        assert_eq!(ff["allowed_extensions"][0], "vexlo@local.app");
        assert!(ff.get("allowed_origins").is_none());
        let cr: serde_json::Value = serde_json::from_str(&manifest("C:\\x\\host.cmd", true)).unwrap();
        assert_eq!(cr["allowed_origins"][0], "chrome-extension://akbbekifmiapbocjcejgjdhdkciljhnj/");
        assert_eq!(cr["type"], "stdio");
    }
}
