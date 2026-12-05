# Vexlo in Rust

Port of the JavaScript engine (`src/core`) to Rust, done in stages so the Electron app keeps working the whole time.
The interface (`src/renderer`) stays exactly as it is: the final app is a Tauri shell that shows the same HTML.

## Rule for every stage
A Rust function is only "done" when it gives the **same answers as the JavaScript original**.
`tools/gen-fixtures.js` runs the JS code over many inputs and writes `vexlo-core/tests/fixtures/*.tsv`;
`vexlo-core/tests/differential.rs` checks Rust against them (`cargo test`, in `rust/`).
After changing the JS helpers run `node rust/tools/gen-fixtures.js` and commit the new fixtures.

## Stages
| # | What | Source in JS | State |
|---|------|--------------|-------|
| 1a | File names, content-disposition, web-page detection, categories (no dependencies) | `util.js`, `category.js` | done, 1100+ cases checked |
| 1b | HTTP client, proxy (HTTP/SOCKS5), speed limiter, multi-connection download with resume | `http.js`, `limiter.js`, `download.js` | next |
| 2 | HLS / DASH segments, ffmpeg merge, yt-dlp media | `hls.js`, `dash.js`, `segmented.js`, `ytdlp.js` | |
| 3a | Schedule, duplicate detection | `schedule.js`, `dupes.js` | done |
| 3b | Queue rules (start order, priority, pause/resume/relink), statistics, saved files | `manager.js`, `stats.js` | done: logic in `vexlo-core` (`queue.rs`, `stats.rs`, checked against the real JS manager), files in `vexlo-net` (`store.rs`) |
| 3c-1 | Local API for the extension (127.0.0.1:6877: Host / Origin / token checks, routes, events), native-messaging host | `api.js`, `native/host.js` | done: decisions in `vexlo-core` (`api.rs`, checked against the real JS server), server in `vexlo-net` (`api.rs`, `native_host.rs`) |
| 3c-2 | Async manager: runs files, HLS/DASH and yt-dlp downloads through the queue rules, saves the list, publishes events, plugs into the API | `manager.js` | done: `vexlo-net/manager.rs` (+ `taskjson.rs`, `resolve.rs`); checked end to end against a local server |
| 3c-3 | Preview, probing a link for the confirm window, extraction | `manager.js` (`probeInfo`, `preview`), `grab.js`, `util.js` | done: `vexlo-core/grab.rs` (page links, title, clipboard link), `archive.rs` (unpack/list commands, listing parsers, failure reason), `vexlo-net/preview.rs`, `import.rs`, `Manager::probe_info` / `preview`; core parts checked against JS |
| 4a-1 | Settings file and the first Tauri shell: main window, tray, hidden start, single instance, start with Windows, `window.vexlo` bridge for the basic calls (list, add, pause, resume, remove, settings, stats, open file/folder, preview) | `src/main/main.js`, `preload.js` | written: `vexlo-net/settings.rs` (checked against the real `clampSettings`), `vexlo-app/` (built only by the `app` CI job, exe kept as an artifact) |
| 4a-2 | The rest of the calls: confirm / progress / extract / update windows, schedule and speed-limit hours, refresh links, native-messaging host, recovery window | `src/main` | partly: schedule and speed-limit hours run in the shell (`Core::run_schedule`); the browser helper is `vexlo-host` (a small program around `native_host.rs`); browser downloads with the duplicate check and the confirm window are in (`vexlo-app/src/external.rs`); "Get links from page" works (`vexlo-net/src/scan.rs`); archive extraction works (`vexlo-net/src/extract.rs`, window in `vexlo-app/src/extract.rs`; WinRAR / 7-Zip / tar, automatic extraction after a download); "Refresh link" works through the extension (`vexlo-app/src/refresh.rs`, including the failed-before replace); the small progress window is in (`vexlo-app/src/progress.rs`); proxy (off / Windows / custom) applies to new transfers and yt-dlp (`vexlo-net/src/sysproxy.rs`); browser pairing: `vexlo-host.exe` next to the app is registered for Firefox / Edge / Chrome (`vexlo-app/src/native_reg.rs`), yt-dlp status / update; notifications (download finished, extraction, schedule; no click action yet); SHA-256, Defender scan, list export / import, bug-report file and "check and repair" are in (`vexlo-app/src/misc.rs`); "when everything is finished" with its countdown window and automatic retry after network errors (`vexlo-app/src/after.rs`); clipboard watch opens the confirmation window (`vexlo-app/src/clip.rs`); updater reads latest.yml from the GitHub release (`vexlo-app/src/update.rs`); start-up guard and recovery window (`vexlo-app/src/recovery.rs`) |
| 4b (started: installer built in CI, hook removes the Electron copy keeping the data, latest.yml for the Electron updater) | Updater, installer, diagnostics, final retest | | |

The Rust crates and the JS engine are compared with the same test servers (`test/server.js`) from stage 1b on.
