//! Vexlo desktop shell: opens the windows, keeps the tray icon, starts with Windows, and hands every call of the pages
//! (`window.vexlo.*`) to the Rust engine. The engine itself lives in `vexlo-net`; nothing here moves bytes.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod external;
mod after;
mod clip;
mod extract;
mod ipc;
mod misc;
mod native_reg;
mod notify;
mod progress;
mod recovery;
mod refresh;
mod update;

use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::menu::MenuBuilder;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager as _, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as _};
use vexlo_net::api::ApiServer;
use vexlo_net::client::{build_client, ClientConfig};
use vexlo_net::manager::{Manager, ManagerConfig};
use vexlo_net::settings;
use vexlo_net::store::{atomic_write, StatsStore};
use vexlo_net::ytdlp::MediaConfig;

pub const BRIDGE: &str = include_str!("bridge.js");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Everything the commands need.
pub struct Core {
    pub manager: Manager,
    pub data_dir: PathBuf,
    pub settings: Mutex<Map<String, Value>>,
    pub stats: Mutex<StatsStore>,
    pub api: Mutex<Option<ApiServer>>,
    pub api_error: Mutex<String>,
    pub quitting: AtomicBool,
    /// speed limit (KB/s) handed to the engine last, -1 = never
    pub applied_limit: AtomicI64,
    pub sched: Mutex<vexlo_core::schedule::State>,
    pub confirms: Mutex<std::collections::HashMap<String, external::Confirm>>,
    pub extracts: Mutex<std::collections::HashMap<String, Arc<extract::Job>>>,
    pub refresh: Mutex<refresh::State>,
    /// the proxy in use ("" = none), also handed to yt-dlp
    pub proxy: Mutex<String>,
    pub after: Mutex<after::AfterState>,
    pub upd: Mutex<update::UpdState>,
    pub retry: Mutex<after::RetryState>,
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl Core {
    pub fn setting_str(&self, k: &str) -> String {
        self.settings.lock().unwrap().get(k).and_then(|v| v.as_str()).unwrap_or("").to_string()
    }

    pub fn setting_bool(&self, k: &str) -> bool {
        self.settings.lock().unwrap().get(k).and_then(|v| v.as_bool()).unwrap_or(false)
    }

    pub fn setting_i64(&self, k: &str) -> i64 {
        self.settings.lock().unwrap().get(k).and_then(|v| v.as_i64()).unwrap_or(0)
    }

    /// Merge changed values into the settings and bring them into range; returns the new settings.
    pub fn patch_settings(&self, patch: Map<String, Value>) -> Map<String, Value> {
        let mut g = self.settings.lock().unwrap();
        for (k, v) in patch {
            g.insert(k, v);
        }
        let c = settings::clamp(&g, &settings::random_token);
        *g = c.clone();
        c
    }

    /// One line in `vexlo-rust.log` next to the settings (what happened at start-up, for finding problems).
    pub fn log(&self, msg: &str) {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(self.data_dir.join("vexlo-rust.log")) {
            let _ = writeln!(f, "{} {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), msg);
        }
    }

    pub fn save_settings(&self) {
        let text = serde_json::to_string_pretty(&Value::Object(self.settings.lock().unwrap().clone())).unwrap_or_default();
        let _ = atomic_write(&settings::file_in(&self.data_dir), &text);
    }

    /// `vi` or `en`: the chosen language, or the system language when set to automatic.
    pub fn lang(&self) -> &'static str {
        match self.setting_str("language").as_str() {
            "vi" => "vi",
            "en" => "en",
            _ => {
                if sys_locale::get_locale().unwrap_or_default().to_lowercase().starts_with("vi") {
                    "vi"
                } else {
                    "en"
                }
            }
        }
    }

    fn local_now() -> vexlo_core::schedule::LocalTime {
        use chrono::{Datelike, Timelike};
        let n = chrono::Local::now();
        vexlo_core::schedule::LocalTime {
            year: n.year(),
            month: n.month(),
            day: n.day(),
            weekday: n.weekday().num_days_from_sunday(),
            hour: n.hour(),
            minute: n.minute(),
        }
    }

    /// The speed limit in force now: the normal one, or the "limit during these hours" one while inside the window.
    pub fn apply_limit(&self) {
        let o = vexlo_core::schedule::LimitOptions {
            limit: self.setting_i64("speedLimitKB") as f64,
            window_enabled: self.setting_bool("limitWindowEnabled"),
            window_from: self.setting_str("limitWindowFrom"),
            window_to: self.setting_str("limitWindowTo"),
            window_limit: self.setting_i64("limitWindowKB") as f64,
        };
        let kb = vexlo_core::schedule::effective_limit_kb(Self::local_now(), &o).max(0.0) as i64;
        if self.applied_limit.swap(kb, Ordering::SeqCst) != kb {
            self.manager.set_speed_limit(kb as u64 * 1024);
        }
    }

    /// Called every 20 seconds: the limit hours, and the "start / stop downloading at" times.
    pub async fn run_schedule(&self, app: &AppHandle) {
        self.apply_limit();
        let sched = vexlo_core::schedule::Schedule {
            enabled: self.setting_bool("scheduleEnabled"),
            start: self.setting_str("scheduleStart"),
            stop: self.setting_str("scheduleStop"),
            days: self
                .settings
                .lock()
                .unwrap()
                .get("scheduleDays")
                .and_then(|d| d.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect())
                .unwrap_or_default(),
        };
        let acts = {
            let mut st = self.sched.lock().unwrap();
            vexlo_core::schedule::due_actions(Self::local_now(), Some(&sched), &mut st, 10)
        };
        for a in acts {
            match a {
                vexlo_core::schedule::Action::Start => {
                    let mut n = 0;
                    for t in self.manager.list() {
                        let paused = t.get("status").and_then(|x| x.as_str()) == Some("paused");
                        let pending = t.get("pending").and_then(|x| x.as_bool()).unwrap_or(false);
                        if paused && !pending {
                            if let Some(id) = t.get("id").and_then(|x| x.as_str()) {
                                self.manager.resume(id);
                                n += 1;
                            }
                        }
                    }
                    let body = if n > 0 {
                        format!("{} {}", notify::say(self, "Đang tải", "Downloading"), n)
                    } else {
                        notify::say(self, "Không có tệp nào đang chờ.", "Nothing is waiting.").to_string()
                    };
                    notify::notify(app, self, notify::say(self, "Lịch tải: bắt đầu", "Schedule: started"), &body);
                }
                vexlo_core::schedule::Action::Stop => {
                    self.manager.pause_all().await;
                    notify::notify(
                        app,
                        self,
                        notify::say(self, "Lịch tải: đã dừng", "Schedule: stopped"),
                        notify::say(self, "Các tệp đang tải được tạm dừng theo giờ đã hẹn.", "Running downloads were paused at the set time."),
                    );
                }
            }
        }
    }

    /// Hand the settings to the parts that use them.
    /// Off, the Windows one, or the one typed by the user: new connections use it from now on.
    pub async fn apply_proxy(&self) {
        let mode = self.setting_str("proxyMode");
        let url = match mode.as_str() {
            "custom" => self.setting_str("proxyUrl"),
            "system" => vexlo_net::sysproxy::system_proxy().await,
            _ => String::new(),
        };
        if *self.proxy.lock().unwrap() == url {
            return;
        }
        let cfg = ClientConfig { proxy: url.clone(), ..ClientConfig::default() };
        match build_client(&cfg) {
            Ok(c) => {
                self.manager.set_client(c);
                self.manager.set_media_proxy(&vexlo_core::proxy::proxy_text(&url));
                *self.proxy.lock().unwrap() = url.clone();
                self.log(&format!("proxy: {}", if url.is_empty() { "off".to_string() } else { "on".to_string() }));
            }
            Err(e) => self.log(&format!("proxy not used: {}", e)),
        }
    }

    pub fn apply_settings(&self, app: &AppHandle) {
        let dir = self.setting_str("downloadDir");
        if !dir.is_empty() {
            self.manager.set_download_dir(std::path::Path::new(&dir));
        }
        self.manager.set_default_connections(self.setting_i64("connections").max(1) as usize);
        self.manager.set_max_concurrent(self.setting_i64("maxConcurrent") as f64);
        self.apply_limit();
        let cookies = self.setting_str("mediaCookies");
        let mut media = MediaConfig::default();
        media.cookies = if cookies == "none" { String::new() } else { cookies };
        media.proxy = vexlo_core::proxy::proxy_text(&self.proxy.lock().unwrap());
        self.manager.set_media_config(media);
        let core = app.state::<Arc<Core>>().inner().clone();
        tauri::async_runtime::spawn(async move { core.apply_proxy().await });
        let auto = app.autolaunch();
        let want = self.setting_bool("startWithOS");
        if auto.is_enabled().unwrap_or(false) != want {
            let _ = if want { auto.enable() } else { auto.disable() };
        }
    }
}

fn tr(lang: &str, vi: &'static str, en: &'static str) -> &'static str {
    if lang == "vi" { vi } else { en }
}

pub fn show_main(app: &AppHandle) {
    open_main(app, false);
}

fn open_main(app: &AppHandle, hidden: bool) {
    if let Some(w) = app.get_webview_window("main") {
        if !hidden {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
        return;
    }
    let lang = app.state::<Arc<Core>>().lang();
    let url = WebviewUrl::App(format!("index.html?lang={}", lang).into());
    let built = WebviewWindowBuilder::new(app, "main", url)
        .title("Vexlo")
        .inner_size(1060.0, 660.0)
        .min_inner_size(860.0, 440.0)
        .visible(false) // shown once the page has loaded: no blank white window while it starts
        .initialization_script(BRIDGE)
        .on_page_load(move |wv, payload| {
            if !hidden && matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                if let Some(w) = wv.app_handle().get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
        })
        .build();
    if let Ok(w) = built {
        if !hidden {
            // never leave it invisible if the page is slow or never reports
            let w2 = w.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(3000)).await;
                if !w2.is_visible().unwrap_or(true) {
                    let _ = w2.show();
                }
            });
        }
        let handle = app.clone();
        w.on_window_event(move |ev| {
            if let WindowEvent::CloseRequested { .. } = ev {
                let core = handle.state::<Arc<Core>>();
                if !core.setting_bool("closeToTray") {
                    core.quitting.store(true, Ordering::SeqCst);
                    handle.exit(0);
                }
            }
            if let WindowEvent::Focused(true) = ev {
                let _ = handle.emit("app:resync", Value::Null);
            }
        });
    }
}

/// The browser helper starts the app through Explorer (which cannot pass `--hidden`) and leaves a fresh flag file.
fn started_hidden_by_helper(data_dir: &std::path::Path) -> bool {
    let f = data_dir.join("start-hidden.flag");
    let age = std::fs::read_to_string(&f).ok().and_then(|t| t.trim().parse::<i64>().ok()).map(|t| now_ms() - t);
    let _ = std::fs::remove_file(&f);
    matches!(age, Some(a) if (0..90_000).contains(&a))
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let lang = app.state::<Arc<Core>>().lang();
    let menu = MenuBuilder::new(app)
        .text("open", tr(lang, "Mở Vexlo", "Open Vexlo"))
        .text("pause", tr(lang, "Tạm dừng tất cả", "Pause all"))
        .text("resume", tr(lang, "Tiếp tục tất cả", "Resume all"))
        .separator()
        .text("quit", tr(lang, "Thoát", "Quit"))
        .build()?;
    let mut b = TrayIconBuilder::with_id("main")
        .tooltip("Vexlo")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| {
            let core = app.state::<Arc<Core>>().inner().clone();
            match ev.id().as_ref() {
                "open" => show_main(app),
                "pause" => {
                    tauri::async_runtime::spawn(async move { core.manager.pause_all().await });
                }
                "resume" => core.manager.resume_all(),
                "quit" => {
                    core.quitting.store(true, Ordering::SeqCst);
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.build(app)?;
    Ok(())
}

/// Start (or restart) the local API the browser extension talks to.
pub async fn start_api(core: &Arc<Core>, app: &AppHandle) {
    let old = core.api.lock().unwrap().take();
    if let Some(old) = old {
        old.close().await;
    }
    let (port, token) = (core.setting_i64("port") as u16, core.setting_str("token"));
    let backend = Arc::new(external::AppBackend { core: core.clone(), app: app.clone() });
    match vexlo_net::api::serve(backend, port, &token, VERSION).await {
        Ok(server) => {
            *core.api_error.lock().unwrap() = String::new();
            *core.api.lock().unwrap() = Some(server);
            core.log(&format!("api listening on {}", port));
        }
        Err(e) => *core.api_error.lock().unwrap() = e.to_string(),
    }
}

/// Engine events go to the pages; a finished download is also counted in the statistics.
fn forward_events(core: Arc<Core>, app: AppHandle) {
    let mut rx = core.manager.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            let (name, data) = match rx.recv().await {
                Ok(x) => x,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            match name.as_str() {
                "added" => {
                    if !data.get("pending").and_then(|p| p.as_bool()).unwrap_or(false) {
                        let _ = app.emit("dl:added", data);
                    }
                }
                "removed" => {
                    let _ = app.emit("dl:removed", data);
                }
                "done" => {
                    ipc::record_done(&core, &data);
                    let name = data.get("filename").and_then(|f| f.as_str()).unwrap_or("");
                    notify::notify(&app, &core, notify::say(&core, "Đã tải xong", "Download finished"), name);
                    after::on_event(&app, &core, true);
                    if extract::auto_wanted(&core, &data) {
                        let (core, app, file) = (core.clone(), app.clone(), data.get("path").and_then(|p| p.as_str()).unwrap_or("").to_string());
                        tauri::async_runtime::spawn(async move {
                            extract::run_extract(&app, &core, &file, "", true, "").await;
                        });
                    }
                    let _ = app.emit("dl:update", data);
                }
                "error" => {
                    refresh::maybe_auto(&core, &data);
                    after::maybe_retry(&core, &data);
                    after::on_event(&app, &core, false);
                    let _ = app.emit("dl:update", data);
                }
                _ => {
                    let _ = app.emit("dl:update", data);
                }
            }
        }
    });
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if !argv.iter().any(|a| a == "--hidden") {
                show_main(app);
            }
        }))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--autostart"])))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![ipc::ipc])
        .setup(|app| {
            let handle = app.handle().clone();
            // same folder as the Electron version, so the list and settings carry over
            let data_dir = handle.path().data_dir()?.join("Vexlo");
            let _ = std::fs::create_dir_all(&data_dir);
            let downloads = handle.path().download_dir().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            let saved: Option<Value> = std::fs::read_to_string(settings::file_in(&data_dir)).ok().and_then(|t| serde_json::from_str(&t).ok());
            let loaded = settings::load(saved.as_ref(), &downloads, &settings::random_token);
            let offset_min = chrono::Local::now().offset().local_minus_utc() / 60;
            let client = build_client(&ClientConfig::default()).map_err(|e| e.to_string())?;
            let core = tauri::async_runtime::block_on(async {
                let manager = Manager::new(
                    ManagerConfig {
                        data_dir: data_dir.clone(),
                        download_dir: PathBuf::from(loaded.get("downloadDir").and_then(|v| v.as_str()).unwrap_or("")),
                        max_concurrent: loaded.get("maxConcurrent").and_then(|v| v.as_u64()).unwrap_or(2) as usize,
                        connections: loaded.get("connections").and_then(|v| v.as_u64()).unwrap_or(8) as usize,
                        speed_limit_bps: loaded.get("speedLimitKB").and_then(|v| v.as_u64()).unwrap_or(0) * 1024,
                        ffmpeg: None,
                        bin_dir: data_dir.join("bin"),
                        media: MediaConfig::default(),
                    },
                    client,
                );
                manager.load();
                Arc::new(Core {
                    manager,
                    stats: Mutex::new(StatsStore::open(&data_dir.join("stats.json"), offset_min, now_ms())),
                    data_dir: data_dir.clone(),
                    settings: Mutex::new(loaded),
                    api: Mutex::new(None),
                    api_error: Mutex::new(String::new()),
                    quitting: AtomicBool::new(false),
                    applied_limit: AtomicI64::new(-1),
                    sched: Mutex::new(Default::default()),
                    confirms: Mutex::new(Default::default()),
                    extracts: Mutex::new(Default::default()),
                    refresh: Mutex::new(Default::default()),
                    proxy: Mutex::new(String::new()),
                    after: Mutex::new(Default::default()),
                    upd: Mutex::new(Default::default()),
                    retry: Mutex::new(Default::default()),
                })
            });
            app.manage(core.clone());
            recovery::watch(handle.clone(), core.clone());
            core.save_settings();
            core.apply_settings(&handle);
            forward_events(core.clone(), handle.clone());
            clip::start(handle.clone(), core.clone());
            update::read_just_updated(&core);
            update::start(handle.clone(), core.clone());
            {
                // ffmpeg joins picture and sound of videos; the Electron app carried one, here it is fetched once
                let core = core.clone();
                tauri::async_runtime::spawn(async move {
                    match core.manager.ensure_ffmpeg().await {
                        Ok(()) => core.log("ffmpeg ready"),
                        Err(e) => core.log(&format!("ffmpeg not available: {}", e)),
                    }
                });
            }
            {
                let (core, handle) = (core.clone(), handle.clone());
                tauri::async_runtime::spawn(async move { start_api(&core, &handle).await });
            }
            {
                let (core, handle) = (core.clone(), handle.clone());
                tauri::async_runtime::spawn(async move {
                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
                        core.run_schedule(&handle).await;
                    }
                });
            }
            {
                // if the port was taken at start (another program, an old copy), keep trying until it is free
                let (core, handle) = (core.clone(), handle.clone());
                tauri::async_runtime::spawn(async move {
                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                        let down = core.api.lock().unwrap().is_none();
                        if down {
                            start_api(&core, &handle).await;
                            let _ = handle.emit("app:status", ipc::app_info(&core));
                        }
                    }
                });
            }
            {
                let core = core.clone();
                std::thread::spawn(move || native_reg::register(&core));
            }
            {
                // ffmpeg joins picture and sound; fetch it in the background if the PC has none
                let core = core.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = core.manager.ensure_ffmpeg().await;
                });
            }
            let tray_ok = build_tray(&handle).is_ok();
            let args: Vec<String> = std::env::args().collect();
            let by_helper = started_hidden_by_helper(&core.data_dir);
            let hidden = tray_ok
                && (args.iter().any(|a| a == "--hidden")
                    || by_helper
                    || (args.iter().any(|a| a == "--autostart") && core.setting_bool("startHidden")));
            open_main(&handle, hidden);
            recovery::started(&handle);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("cannot start Vexlo");
    app.run(|handle, event| match event {
        // closing the last window only hides the app in the tray; "Quit" asks for a real exit
        RunEvent::ExitRequested { api, code, .. } => {
            let core = handle.state::<Arc<Core>>();
            if code.is_none() && !core.quitting.load(Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
        RunEvent::Exit => {
            let core = handle.state::<Arc<Core>>();
            core.manager.save_now();
            let _ = core.stats.lock().unwrap().save();
        }
        _ => {}
    });
}
