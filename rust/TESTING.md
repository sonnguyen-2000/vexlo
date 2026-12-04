# Trying the Rust build by hand

Download the artifact `vexlo-rust-app` of the latest green run of the `rust-core` workflow (Actions tab).
Use a test PC or back up `%APPDATA%\Vexlo` first: the Rust build shares that folder with the Electron app.

Files in the artifact: `Vexlo-Setup-<version>.exe` (installer), `Vexlo.exe` + `vexlo-host.exe` (portable, keep them in one folder), `latest.yml`.

## 1. Start
- [ ] Starts, shows the list and settings of the Electron app. No white window; closing goes to the tray; the tray icon reopens it.
- [ ] Only one copy runs (start it twice: the second just shows the first).
- [ ] Settings > Browser says "ready" (port 6877 free: Electron must not be running).

## 2. Browser
- [ ] The extension connects (pairing code is read through the browser helper).
- [ ] Close Vexlo, download from the browser: Vexlo starts and takes the download.
- [ ] Confirmation window shows name, size and thumbnail; Start / Cancel work; closing it removes the task.
- [ ] Download of 1 to 3 files opens the small progress window (when enabled).

## 3. Downloads
- [ ] Pause, resume, remove, priority, speed limit, schedule hours.
- [ ] Failed download > Refresh link (needs the extension): continues or restarts.
- [ ] Switch Wi-Fi off during a download: it retries by itself when the network is back.
- [ ] Page grabber ("Get links from page").
- [ ] Video from YouTube or another site (yt-dlp + ffmpeg download by themselves on first use; look at `%APPDATA%\Vexlo\vexlo-rust.log` if it fails).

## 4. Extras
- [ ] Extract a zip / rar / 7z (window, progress, cancel, wrong password).
- [ ] "When everything is finished": countdown window, Cancel, Do it now (try "close Vexlo" first).
- [ ] SHA-256, Defender scan, export / import list, export log, Check and repair.
- [ ] Proxy: off / Windows / custom.
- [ ] Notifications (download finished, schedule).
- [ ] Clipboard watch: copy a file link, the confirmation window opens.

## 5. Installer and update (test PC only)
- [ ] Setup over an Electron install: the Electron copy is removed, list and settings are kept, extension still connects.
- [ ] Uninstall: tray app stops, browser helper entries are removed.
- [ ] Update: publish a release with a higher version and its `latest.yml`; "Check for updates" downloads it, the app restarts into the new version and says "updated to ...".
