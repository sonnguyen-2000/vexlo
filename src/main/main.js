'use strict';
const path = require('path');
const fs = require('fs');
const crypto = require('crypto');
const {
  app, BrowserWindow, Tray, Menu, ipcMain, dialog, shell, clipboard, Notification, nativeImage, nativeTheme, screen, net, session, powerMonitor,
} = require('electron');
const { detectKind } = require('../core/manager');
const { extractPageLinks, pageTitle } = require('../core/grab');
const { DEFAULT_UA } = require('../core/http');
const coreHttp = require('../core/http');
const ytdlp = require('../core/ytdlp');
const { Stats } = require('../core/stats');
const { categoryOf } = require('../core/category');
const { EngineClient } = require('../core/engine-client');
const { createApi } = require('../core/api');
const { folderFor } = require('../core/category');
const { findDuplicate } = require('../core/dupes');
const {
  uniquePath, downloadLinkIn, plainNotes, parseImportList, isArchive, extractDirFor, extractDirIn, entriesCommand, parseListedEntries, extractCommands, explainExtractFailure, listCommand, parseListedTotal,
} = require('../core/util');
const { dueActions, effectiveLimitKB } = require('../core/schedule');
const { execFile } = require('child_process');
const I18N = require('../renderer/i18n');

const VERSION = require('../../package.json').version;
const RENDERER = path.join(__dirname, '..', 'renderer');
const Health = require('./health');
const ICON = path.join(__dirname, '..', '..', 'build', 'icon.png');
const TRAY_ICON = path.join(__dirname, '..', '..', 'build', 'tray.png');
const EXT_DIR = app.isPackaged ? path.join(process.resourcesPath, 'extension') : path.join(__dirname, '..', '..', 'extension');

const DEFAULTS = {
  downloadDir: '', categorize: true, maxConcurrent: 2, connections: 8, speedLimitKB: 0, confirm: true,
  closeToTray: true, startWithOS: false, startHidden: true, notify: true, port: 6877, token: '', deleteMode: 'ask',
  progressWindow: true, progressFloat: true, progressAutoClose: true, progressOnError: 'ask',
  scheduleEnabled: false, scheduleStart: '01:00', scheduleStop: '', scheduleDays: [0, 1, 2, 3, 4, 5, 6],
  autoUpdate: true, language: 'auto', theme: 'system', mediaCookies: 'none', clipboardWatch: false, autoExtract: false, extractToolDir: '', proxyMode: 'off', proxyUrl: '',
  limitWindowEnabled: false, limitWindowFrom: '08:00', limitWindowTo: '22:00', limitWindowKB: 500,
};

let settings = { ...DEFAULTS };
let manager = null;
let api = null;
let apiError = '';
let mainWin = null;
let tray = null;
let quitting = false;
const confirmWins = new Map(); // webContents.id -> { id, win }
const progressWins = new Map(); // webContents.id -> { id, win }
const progressByTask = new Map(); // task id -> BrowserWindow

// ------------------------------------------------------------------ settings

const settingsFile = () => path.join(app.getPath('userData'), 'settings.json');

function clampSettings(s) {
  const n = (v, lo, hi, d) => { const x = Math.round(Number(v)); return Number.isFinite(x) ? Math.min(hi, Math.max(lo, x)) : d; };
  return {
    downloadDir: typeof s.downloadDir === 'string' && s.downloadDir ? s.downloadDir : '',
    categorize: !!s.categorize,
    maxConcurrent: n(s.maxConcurrent, 1, 10, DEFAULTS.maxConcurrent),
    connections: n(s.connections, 1, 32, DEFAULTS.connections),
    speedLimitKB: n(s.speedLimitKB, 0, 10 * 1024 * 1024, 0),
    confirm: !!s.confirm,
    closeToTray: !!s.closeToTray,
    startWithOS: !!s.startWithOS,
    startHidden: s.startHidden !== false,
    notify: !!s.notify,
    progressWindow: s.progressWindow !== false,
    language: ['auto', 'vi', 'en'].includes(s.language) ? s.language : 'auto',
    theme: ['system', 'light', 'dark'].includes(s.theme) ? s.theme : 'system',
    mediaCookies: ['none', 'firefox', 'chrome', 'edge', 'brave'].includes(s.mediaCookies) ? s.mediaCookies : 'none',
    progressFloat: s.progressFloat !== false,
    progressAutoClose: s.progressAutoClose !== false,
    progressOnError: ['ask', 'close', 'keep'].includes(s.progressOnError) ? s.progressOnError : 'ask',
    scheduleEnabled: !!s.scheduleEnabled,
    scheduleStart: /^([01]?\d|2[0-3]):[0-5]\d$/.test(String(s.scheduleStart || '')) ? String(s.scheduleStart) : DEFAULTS.scheduleStart,
    scheduleStop: /^([01]?\d|2[0-3]):[0-5]\d$/.test(String(s.scheduleStop || '')) ? String(s.scheduleStop) : '',
    scheduleDays: Array.isArray(s.scheduleDays) ? [...new Set(s.scheduleDays.map(Number).filter((d) => Number.isInteger(d) && d >= 0 && d <= 6))] : DEFAULTS.scheduleDays,
    autoUpdate: s.autoUpdate !== false,
    clipboardWatch: !!s.clipboardWatch,
    autoExtract: !!s.autoExtract,
    extractToolDir: typeof s.extractToolDir === 'string' ? s.extractToolDir.trim().slice(0, 500) : '',
    proxyMode: ['off', 'system', 'custom'].includes(s.proxyMode) ? s.proxyMode : 'off',
    proxyUrl: typeof s.proxyUrl === 'string' ? s.proxyUrl.trim().slice(0, 300) : '',
    limitWindowEnabled: !!s.limitWindowEnabled,
    limitWindowFrom: /^([01]?\d|2[0-3]):[0-5]\d$/.test(String(s.limitWindowFrom || '')) ? String(s.limitWindowFrom) : DEFAULTS.limitWindowFrom,
    limitWindowTo: /^([01]?\d|2[0-3]):[0-5]\d$/.test(String(s.limitWindowTo || '')) ? String(s.limitWindowTo) : DEFAULTS.limitWindowTo,
    limitWindowKB: n(s.limitWindowKB, 0, 10 * 1024 * 1024, DEFAULTS.limitWindowKB),
    deleteMode: ['ask', 'list', 'files'].includes(s.deleteMode) ? s.deleteMode : 'ask',
    port: n(s.port, 1024, 65535, DEFAULTS.port),
    token: typeof s.token === 'string' && s.token ? s.token : crypto.randomBytes(12).toString('hex'),
  };
}

/** The installer can ask "start Vexlo with Windows?" and leaves a flag file; the app turns it into the real setting once. */
function applyInstallerOptions() {
  const flag = path.join(app.getPath('userData'), 'autostart.flag');
  try {
    if (fs.existsSync(flag)) {
      const yes = fs.readFileSync(flag, 'utf8').trim() === '1';
      settings = clampSettings({ ...settings, startWithOS: yes });
      saveSettings();
      fs.unlinkSync(flag);
    }
  } catch { /* ignore */ }
}

function loadSettings() {
  let saved = {};
  try { saved = JSON.parse(fs.readFileSync(settingsFile(), 'utf8')); } catch { /* first run */ }
  settings = clampSettings({ ...DEFAULTS, downloadDir: app.getPath('downloads'), ...saved });
  try { nativeTheme.themeSource = settings.theme; } catch { /* keep the system theme */ } // before any window exists: no flash of the wrong colours
  saveSettings();
}

let tempDir = null; // { real, temp }: the saved download folder could not be reached at start, so a temporary one is used for this run
function saveSettings() {
  // The unreachable folder the user chose stays in the file (it works again when the drive is back); only a new choice replaces it.
  const out = tempDir && settings.downloadDir === tempDir.temp ? { ...settings, downloadDir: tempDir.real } : settings;
  try { fs.mkdirSync(path.dirname(settingsFile()), { recursive: true }); fs.writeFileSync(settingsFile(), JSON.stringify(out, null, 2)); } catch { /* ignore */ }
}

/** 'vi' or 'en': the chosen language, or the system language when set to automatic. */
function uiLang() {
  if (settings && settings.language === 'vi') { return 'vi'; }
  if (settings && settings.language === 'en') { return 'en'; }
  return String(app.getLocale() || '').toLowerCase().startsWith('vi') ? 'vi' : 'en';
}
function T(key, vars) { I18N.setLang(uiLang()); return I18N.tr(key, vars); }
const pageOpts = () => ({ query: { lang: uiLang() } });

/** The speed limit in force now: the normal one, or the "limit during these hours" one while inside the window. */
let appliedLimit = -1;
function currentLimitKB() {
  return effectiveLimitKB(new Date(), {
    limit: settings.speedLimitKB, windowEnabled: settings.limitWindowEnabled, windowFrom: settings.limitWindowFrom,
    windowTo: settings.limitWindowTo, windowLimit: settings.limitWindowKB,
  });
}
function applyLimit() {
  if (!manager) { return; }
  const kb = currentLimitKB();
  if (kb !== appliedLimit) { appliedLimit = kb; manager.setSpeedLimit(kb * 1024); }
}

// ---- extract an archive next to itself, into a new folder named after it (Windows ships tar.exe, which reads zip/7z/tar/rar...).
// tar refuses entries that would land outside the target folder, so a hostile archive cannot overwrite other files.
function extractArchive(file, password = '', hooks = {}) {
  return new Promise((resolve) => {
    const dest = hooks.dest || extractDirFor(file);
    const existed = fs.existsSync(dest); // a folder the user pointed at is never deleted, only one we made
    const cleanup = () => { if (!existed) { try { fs.rmSync(dest, { recursive: true, force: true }); } catch { /* ignore */ } } };
    try { fs.mkdirSync(dest, { recursive: true }); } catch (e) { return resolve({ ok: false, error: e.message, attempts: [] }); }
    if (hooks.onDest) { hooks.onDest(dest); }
    const cmds = extractCommands(file, dest, { password, toolDir: settings.extractToolDir }); // WinRAR / 7-Zip when installed (better for .rar and .7z), then tar
    const attempts = [];
    const next = (i) => {
      if (hooks.cancelled && hooks.cancelled()) {
        cleanup();
        return resolve({ ok: false, canceled: true, attempts });
      }
      if (i >= cmds.length) {
        cleanup(); // the folder is new and ours: remove the leftovers of a failed try
        const detail = attempts.map((a) => `${a.name} (${a.code}): ${a.msg}`).join('\n');
        netLog.push(`${new Date().toISOString().slice(11, 19)} extract failed for ${path.basename(file)}: ${detail.replace(/\n/g, ' | ')}`);
        return resolve({ ok: false, error: attempts.length ? attempts[0].msg : '', attempts, reason: explainExtractFailure(attempts) });
      }
      const c = cmds[i];
      // maxBuffer: 7-Zip lists every file it extracts, which would overflow the default 1 MB and kill it half way
      const child = execFile(c.exe, c.args, { timeout: 60 * 60 * 1000, windowsHide: true, maxBuffer: 256 * 1024 * 1024 }, (err, stdout, stderr) => {
        // exit code 1 of WinRAR / 7-Zip is only a warning (for example one file could not be set to its original date)
        if (!err || (err.code === 1 && c.name !== 'tar')) { return resolve({ ok: true, dir: dest, with: c.name }); }
        const text = String(stderr || stdout || err.message || '').split('\n').map((x) => x.trim()).filter(Boolean);
        const line = text.find((x) => /error|cannot|can't|unable|fail|password|crc|corrupt|unexpected|not /i.test(x)) || text[0] || err.message || '';
        attempts.push({ name: c.name, code: typeof err.code === 'number' ? err.code : (err.code || err.signal || '?'), msg: String(line).slice(0, 200) });
        return next(i + 1);
      });
      if (hooks.onStart) { hooks.onStart(c.name, child); }
      if (child.stdin) { child.stdin.on('error', () => {}); child.stdin.end(); } // never wait for a password prompt
    };
    next(0);
  });
}
const EXTRACT_REASON = {
  password: 'File nén có mật khẩu. Bấm chuột phải vào tệp, chọn "Giải nén tại đây" rồi nhập mật khẩu.',
  corrupt: 'File nén bị lỗi hoặc tải chưa trọn vẹn. Hãy thử tải lại, hoặc mở bằng WinRAR để xem chi tiết.',
  format: 'Không nhận ra định dạng file, hoặc là một phần của bộ nhiều tệp (part1, part2...). Hãy tải đủ các phần rồi mở phần đầu bằng WinRAR.',
  missing: 'Không tìm thấy chương trình giải nén. Hãy cài WinRAR hoặc 7-Zip.',
  space: 'Ổ đĩa không đủ chỗ trống để giải nén.',
  unknown: 'Không rõ nguyên nhân. Hãy thử mở file bằng WinRAR để xem thông báo lỗi.',
};
// ---- extraction window: what is being extracted, how far it is, and when it is finished
const extractJobs = new Map(); // webContents id -> job

/** Bytes inside a folder (what has been extracted so far). Walks the tree without blocking, capped for huge trees. */
async function dirSize(root, cap = 200000) {
  let total = 0;
  let seen = 0;
  const stack = [root];
  while (stack.length && seen < cap) {
    const d = stack.pop();
    let list = [];
    try { list = await fs.promises.readdir(d, { withFileTypes: true }); } catch { continue; }
    for (const e of list) {
      seen++;
      const f = path.join(d, e.name);
      if (e.isDirectory()) { stack.push(f); } else { try { total += (await fs.promises.stat(f)).size; } catch { /* vanished */ } }
    }
  }
  return total;
}

/** Total unpacked size read from the archive's listing (0 when the tools cannot tell: the window then shows a moving bar). */
function listTotal(file, password) {
  const c = listCommand(file, { password, toolDir: settings.extractToolDir });
  if (!c) { return Promise.resolve(0); }
  return new Promise((resolve) => {
    const child = execFile(c.exe, c.args, { timeout: 90 * 1000, windowsHide: true, maxBuffer: 256 * 1024 * 1024 }, (err, out) => {
      resolve(err && err.code !== 1 ? 0 : parseListedTotal(c.name, out));
    });
    if (child.stdin) { child.stdin.on('error', () => {}); child.stdin.end(); }
  });
}

function createExtractJob(file, auto) {
  const win = new BrowserWindow(baseOptions({
    width: 440, height: 200, useContentSize: true, resizable: false, minimizable: true, maximizable: false, title: T('Giải nén'),
  }));
  win.setMenu(null);
  secureWindow(win);
  const job = {
    file, auto, win, child: null, cancelled: false, dest: '', poll: 0, shown: false, showTimer: 0,
    state: { name: path.basename(file), phase: 'prepare', total: 0, done: 0, percent: -1, startedAt: Date.now(), endedAt: 0, tool: '', reasonText: '', tech: '' },
  };
  const wcId = win.webContents.id;
  extractJobs.set(wcId, job);
  win.loadFile(path.join(RENDERER, 'extract.html'), pageOpts()).catch(() => {});
  // A small archive finishes at once: only show the window when it takes a moment.
  job.showTimer = setTimeout(() => { reveal(job); }, 700);
  win.on('closed', () => { extractJobs.delete(wcId); clearTimeout(job.showTimer); });
  return job;
}
function reveal(job) {
  if (job.shown || job.win.isDestroyed()) { return; }
  job.shown = true;
  popOnTop(job.win);
  job.win.showInactive();
}
function pushExtract(job) {
  if (!job.win.isDestroyed()) { job.win.webContents.send('extract:update', job.state); }
}

/** Extract `file` next to itself with a progress window. Resolves with the extractArchive result (plus needPassword for the caller). */
async function runExtract(file, { password = '', auto = false, dest = '' } = {}) {
  const job = createExtractJob(file, auto);
  const st = job.state;
  try {
    st.total = await listTotal(file, password);
    st.phase = 'extract';
    pushExtract(job);
    const baseline = dest && fs.existsSync(dest) ? await dirSize(dest) : 0; // what the chosen folder already held before we started
    job.poll = setInterval(async () => {
      if (!job.dest || job.win.isDestroyed()) { return; }
      st.done = Math.max(0, (await dirSize(job.dest)) - baseline);
      st.percent = st.total ? Math.min(99, Math.floor((st.done / st.total) * 100)) : -1;
      pushExtract(job);
    }, 800);
    const r = await extractArchive(file, password, {
      dest,
      onDest: (d) => { job.dest = d; },
      onStart: (name, child) => { job.child = child; st.tool = name; pushExtract(job); },
      cancelled: () => job.cancelled,
    });
    clearInterval(job.poll);
    st.endedAt = Date.now();
    const gone = job.win.isDestroyed();
    if (r.ok) {
      st.phase = 'done'; st.percent = 100; st.tool = r.with || st.tool; job.dest = r.dir;
      st.done = Math.max(0, (await dirSize(r.dir)) - baseline);
      if (gone || !job.shown) {
        if (!gone) { job.win.destroy(); }
        if (settings.notify && Notification.isSupported()) {
          const n = new Notification({ title: T('Đã giải nén'), body: path.basename(r.dir), silent: true });
          n.on('click', () => shell.openPath(r.dir));
          n.show();
        }
      } else { pushExtract(job); }
      return r;
    }
    if (r.canceled || (r.reason === 'password' && !auto)) { if (!gone) { job.win.destroy(); } return r; } // the main window asks for the password
    st.phase = 'error';
    st.reasonText = EXTRACT_REASON[r.reason] || EXTRACT_REASON.unknown;
    st.tech = (r.attempts || []).map((a) => `${a.name} (${a.code}): ${a.msg}`).join('\n');
    if (gone) {
      if (settings.notify && Notification.isSupported()) { new Notification({ title: T('Không giải nén được'), body: `${path.basename(file)}: ${T(st.reasonText)}`, silent: true }).show(); }
    } else { reveal(job); pushExtract(job); }
    return r;
  } finally { clearInterval(job.poll); }
}

// ---- YouTube / TikTok / Facebook through yt-dlp (downloaded once into the app's data folder, see core/ytdlp.js)
const toolsDir = () => path.join(app.getPath('userData'), 'tools');
function mediaConfig() {
  // Vexlo itself can act as the JavaScript runtime YouTube needs (ELECTRON_RUN_AS_NODE), so nothing else has to be installed.
  return { cookies: settings.mediaCookies === 'none' ? '' : settings.mediaCookies, jsRuntime: process.execPath };
}

// ---- proxy: off, the Windows/system one, or typed by the user. HTTP and SOCKS5 proxies.
let proxyTick = 0;
async function applyProxy() {
  if (!manager) { return; }
  let url = '';
  if (settings.proxyMode === 'custom') { url = settings.proxyUrl; }
  else if (settings.proxyMode === 'system') {
    try {
      const r = await session.defaultSession.resolveProxy('https://www.example.com');
      const m = /^\s*(?:PROXY|HTTPS)\s+([^;\s]+)/i.exec(r || ''); // "PROXY host:port; DIRECT" (first entry only)
      const k = /^\s*SOCKS5?\s+([^;\s]+)/i.exec(r || '');
      url = m ? m[1] : k ? 'socks5://' + k[1] : '';
    } catch { url = ''; }
  }
  if (manager && manager.proxy !== url) { manager.proxy = url; }
  coreHttp.setProxy(url); // the app itself downloads yt-dlp with it
}

function applySettings(prev) {
  try { nativeTheme.themeSource = settings.theme; } catch { /* keep the system theme */ } // every window follows: the CSS reads prefers-color-scheme
  manager.downloadDir = settings.downloadDir;
  manager.connections = settings.connections;
  manager.setMaxConcurrent(settings.maxConcurrent);
  appliedLimit = -1;
  applyLimit();
  manager.media = mediaConfig();
  try { app.setLoginItemSettings({ openAtLogin: settings.startWithOS, path: process.execPath, args: settings.startHidden ? ['--hidden'] : [] }); } catch { /* unsupported platform */ }
  if (!prev || prev.port !== settings.port || prev.token !== settings.token) { startApi(); }
  setClipboardWatch(settings.clipboardWatch);
  applyProxy();
}

// ---- optional: offer to download when a file link is copied (off by default, polls only while enabled)
let clipTimer = null;
let clipLast = '';
function setClipboardWatch(on) {
  if (!on) { if (clipTimer) { clearInterval(clipTimer); clipTimer = null; } return; }
  if (clipTimer) { return; }
  try { clipLast = clipboard.readText(); } catch { clipLast = ''; } // what is already there is not offered
  clipTimer = setInterval(() => {
    let text = '';
    try { text = clipboard.readText(); } catch { return; }
    if (text === clipLast) { return; }
    clipLast = text;
    const one = String(text || '').trim();
    const url = downloadLinkIn(text) || (one.length < 2048 && !/\s/.test(one) && ytdlp.isMediaUrl(one) ? one : '');
    if (!url || !manager || !Notification.isSupported()) { return; }
    if (manager.list().some((t) => t.url === url && t.status !== 'error')) { return; }
    const n = new Notification({ title: T('Vexlo: phát hiện link tải'), body: T('{u}\nBấm để tải bằng Vexlo', { u: url.length > 90 ? url.slice(0, 87) + '...' : url }), silent: true });
    n.on('click', () => { if (manager) { handleExternalAdd([{ url }]); } });
    n.show();
  }, 1500);
}


// ------------------------------------------------------------------ pairing with the Firefox extension (native messaging)

const NATIVE_NAME = 'dev.vexlo.host';
const EXT_ID = 'vexlo@local.app';
// Edge/Chrome extension IDs allowed to ask for the pairing code. The first one is the unpacked build (fixed by tools/edge-key.txt);
// add the ID that Edge Add-ons / Chrome Web Store give the published extension here too.
const CHROMIUM_EXT_IDS = ['akbbekifmiapbocjcejgjdhdkciljhnj'];

/** Lets the extension ask this app for its port + pairing code, so nothing has to be typed. Windows/Firefox only; never fatal. */
function registerNativeHost() {
  if (process.platform !== 'win32') { return; }
  try {
    const hostJs = app.isPackaged ? path.join(process.resourcesPath, 'native', 'host.js') : path.join(__dirname, '..', '..', 'native', 'host.js');
    const dir = path.join(app.getPath('userData'), 'native');
    fs.mkdirSync(dir, { recursive: true });
    const cmd = path.join(dir, 'host.cmd');
    fs.writeFileSync(cmd, `@echo off\r\nset ELECTRON_RUN_AS_NODE=1\r\n"${process.execPath}" "${hostJs}" "${settingsFile()}" "${app.isPackaged ? process.execPath : ''}"\r\n`);
    const reg = (key, file) => execFile('reg', ['add', key + '\\' + NATIVE_NAME, '/ve', '/t', 'REG_SZ', '/d', file, '/f'], { windowsHide: true }, () => {});
    // Firefox
    const ffManifest = path.join(dir, 'host.json');
    fs.writeFileSync(ffManifest, JSON.stringify({
      name: NATIVE_NAME, description: 'Vexlo pairing', path: cmd, type: 'stdio', allowed_extensions: [EXT_ID],
    }, null, 2));
    reg('HKCU\\Software\\Mozilla\\NativeMessagingHosts', ffManifest);
    // Edge / Chrome (the extension ID is fixed by the "key" in the Edge build's manifest)
    const crManifest = path.join(dir, 'host-chromium.json');
    fs.writeFileSync(crManifest, JSON.stringify({
      name: NATIVE_NAME, description: 'Vexlo pairing', path: cmd, type: 'stdio', allowed_origins: CHROMIUM_EXT_IDS.map((id) => `chrome-extension://${id}/`),
    }, null, 2));
    reg('HKCU\\Software\\Microsoft\\Edge\\NativeMessagingHosts', crManifest);
    reg('HKCU\\Software\\Google\\Chrome\\NativeMessagingHosts', crManifest);
  } catch { /* the extension can still be paired by hand in its options */ }
}

// ------------------------------------------------------------------ API for the browser extension

async function startApi() {
  if (api) { try { await api.close(); } catch { /* ignore */ } api = null; }
  apiError = '';
  api = createApi(manager, {
    port: settings.port, token: settings.token, version: VERSION,
    onAdd: handleExternalAdd, getRefreshPending, onShowWindow: () => {}, getSettings: () => ({ confirm: settings.confirm }),
  });
  try { await api.listen(); } catch (e) {
    apiError = e.code === 'EADDRINUSE' ? T('Cổng {port} đang được chương trình khác dùng', { port: settings.port }) : String(e.message || e);
    api = null;
  }
  slog(api ? `api listening on ${settings.port}` : 'api not listening: ' + apiError);
  broadcast('app:status', appInfo());
}

function categoryDir(nameOrUrl, kind) {
  return settings.categorize ? folderFor(settings.downloadDir, nameOrUrl, kind) : settings.downloadDir;
}

/** "Tệp trùng tên" warning shown in the confirmation window; '' when there is nothing to warn about. */
function dupNote(filename, dir) {
  if (!filename || !dir) { return ''; }
  const full = path.join(dir, filename);
  if (!fs.existsSync(full)) { return ''; }
  const alt = path.basename(uniquePath(dir, filename));
  return T('Tệp "{f}" đã có trong thư mục này. Bản mới sẽ được lưu thành "{alt}".', { f: filename, alt });
}

function notifyDuplicate(task) {
  if (Notification.isSupported()) { new Notification({ title: 'Vexlo', body: T('Đã có trong danh sách tải: {f}', { f: task.filename || task.url }), silent: true }).show(); }
}

/** Items coming from the browser: show an IDM-style confirmation window unless the user turned it off. */
// ---- "Refresh link": a failed download whose signed link expired waits here for a fresh capture of its page
let refreshReq = 0; // grows with every press of "Refresh link": the extension starts over for a page whose number went up
const refreshWanted = new Map(); // task id -> { page, kind, at, opened, req }
const stripHash = (u) => String(u || '').split('#')[0];
let extPollAt = 0; // last time the browser extension asked what to refresh: while it does, links are refreshed in a background tab
const extensionAlive = () => Date.now() - extPollAt < 15000;
function getRefreshPending() {
  extPollAt = Date.now();
  const out = [];
  const seen = new Map();
  for (const [id, w] of refreshWanted) {
    const t = manager && manager.get(id);
    if (!t || t.state.status !== 'error' || Date.now() - w.at > 30 * 60 * 1000) { refreshWanted.delete(id); continue; }
    const k = stripHash(w.page) + '|' + w.kind; // many files of one page need only one visit
    if (seen.has(k)) { seen.get(k).req = Math.max(seen.get(k).req, w.req || 0); continue; }
    const o = { page: w.page, kind: w.kind, opened: !!w.opened, req: w.req || 0 };
    seen.set(k, o);
    out.push(o);
  }
  return out;
}
function takeRefresh(page) {
  let first = '';
  for (const [id, w] of [...refreshWanted]) {
    if (stripHash(w.page) === stripHash(page)) { refreshWanted.delete(id); if (!first) { first = id; } }
  }
  return first;
}

/** Ask for a fresh link for a failed download. The browser extension does the work in a background tab; the app never starts or opens the
 *  browser itself. When the extension is not running the request waits (30 minutes) until it is. Returns false when there is nothing to refresh from. */
function requestRefresh(id, { auto = false } = {}) {
  const t = manager && manager.get(id);
  const page = t && t.state.meta && t.state.meta.page;
  // a finished download whose file was deleted can be fetched again the same way
  const gone = !!t && t.state.status === 'done' && !!t.state.path && !fs.existsSync(t.state.path);
  if (!t || (t.state.status !== 'error' && !gone) || !page || !/^https?:\/\//i.test(page)) { return false; }
  const prev = refreshWanted.get(id);
  if (prev && auto) { return true; }
  // Pressed again after a failed try: start over (a new request number makes the extension forget its waiting time and open the page again).
  refreshWanted.set(id, { page, kind: t.state.kind, at: Date.now(), opened: false, req: ++refreshReq }); // the extension picks it up and works in a background tab
  return true;
}

// A link that stopped working in the middle of a download (expired signature, refused): ask for a fresh one by itself, twice at most.
const AUTH_ERR = /HTTP (401|403|410)\b|hết hạn/;
const autoRefreshes = new Map(); // task id -> attempts
function maybeAutoRefreshLink(s) {
  if (!manager || s.status !== 'error' || !AUTH_ERR.test(String(s.error || ''))) { return; }
  const n = autoRefreshes.get(s.id) || 0;
  if (n >= 2 || !extensionAlive()) { return; } // never pops a window up on its own: only with the extension in the background
  if (requestRefresh(s.id, { auto: true })) {
    autoRefreshes.set(s.id, n + 1);
    netLog.push(`${new Date().toISOString().slice(11, 19)} ${s.filename || s.id}: link expired, fetching a new one (${n + 1}/2)`);
  }
}

// A page can expose several links at once (master + media playlist, two qualities...). Only the first capture after "Refresh link" counts.
const justRefreshed = new Map(); // "page|kind" -> { at, id }
const refreshKey = (page, kind) => stripHash(page) + '|' + kind;

function handleExternalAdd(items) {
  const ask = settings.confirm && items.length <= 3;
  return items.map((it) => {
    const pageOf = it.meta && it.meta.page ? it.meta.page : it.page;
    const refreshed = takeRefresh(pageOf);
    const kind = detectKind(it.url, it.kind);
    const rk = refreshKey(pageOf, kind);
    if (refreshed) {
      justRefreshed.set(rk, { at: Date.now(), id: '' });
      // A plain file with data already on disk keeps it: continue with the new address instead of starting over.
      const old = manager.get(refreshed);
      const st = old && old.state;
      if (st && kind === 'file' && st.kind === 'file' && st.downloaded > 0 && ['error', 'paused'].includes(st.status) && (!st.size || !it.size || Number(it.size) === st.size)) {
        justRefreshed.set(rk, { at: Date.now(), id: refreshed });
        Promise.resolve(manager.relink(refreshed, { url: it.url, headers: it.headers, size: it.size })).then((ok) => {
          if (!ok) { justRefreshed.delete(rk); handleExternalAdd([it]); }
        }).catch(() => {});
        return refreshed;
      }
    } else {
      const j = justRefreshed.get(rk);
      if (j && Date.now() - j.at < 20000 && j.id) { return j.id; } // same page, same kind, moments after a refresh: not a second download
    }
    const dir = categoryDir(it.filename || it.url, kind);
    const dup = findDuplicate(manager.list(), {
      url: it.url, filename: it.filename, dir, page: pageOf, title: it.meta && it.meta.title, kind,
    }, { exists: fs.existsSync });
    if (dup && dup.type === 'active') { notifyDuplicate(dup.task); return dup.task.id; } // already in the list: never download twice
    const replaceId = dup && dup.type === 'error' ? dup.task.id : undefined; // failed before: replace it, keep the plain name
    const filename = it.filename || (replaceId ? dup.task.filename : undefined);
    const askNow = ask && !refreshed; // a link the user asked to refresh starts at once, no confirmation window
    // The windows of the downloads this one replaces would stay behind on their error: close them, the new one takes the spot.
    let oldPos = null;
    // finished downloads of the same file whose file is gone from the disk: only the new one stays in the list
    const goneIds = manager.list().filter((t) => t.status === 'done' && t.path && !fs.existsSync(t.path)
      && (stripHash(t.url) === stripHash(it.url) || (filename && String(t.filename).toLowerCase() === String(filename).toLowerCase()) || t.id === refreshed)).map((t) => t.id);
    for (const oid of [refreshed, replaceId, ...goneIds]) {
      const w = oid && progressByTask.get(oid);
      if (w && !w.isDestroyed()) { oldPos = w.getPosition(); w.destroy(); }
    }
    for (const gid of goneIds) { if (gid !== replaceId) { manager.remove(gid, { deleteFile: false }).catch(() => {}); } }
    const id = manager.add({
      ...it, filename, replaceId, dir, autoBase: settings.categorize && !it.filename ? settings.downloadDir : '', connections: settings.connections, start: !askNow, pending: askNow,
    });
    if (refreshed) { justRefreshed.set(rk, { at: Date.now(), id }); autoRefreshes.set(id, autoRefreshes.get(refreshed) || 0); } // the new download inherits the count: no endless refresh loop
    if (askNow) { openConfirm(id, { replaced: !!replaceId }); } else if (items.length <= 3 || oldPos) { openProgress(id, oldPos); }
    return id;
  });
}

// ------------------------------------------------------------------ windows

function secureWindow(win) {
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  win.webContents.on('will-navigate', (e) => e.preventDefault());
}

function baseOptions(extra) {
  return {
    show: false, autoHideMenuBar: true, backgroundColor: nativeTheme.shouldUseDarkColors ? '#17191c' : '#f4f6f8',
    icon: fs.existsSync(ICON) ? ICON : undefined,
    webPreferences: { preload: path.join(__dirname, 'preload.js'), contextIsolation: true, nodeIntegration: false, sandbox: true },
    ...extra,
  };
}

function createMainWindow({ hidden = false } = {}) {
  mainWin = new BrowserWindow(baseOptions({ width: 1060, height: 660, minWidth: 860, minHeight: 440, title: 'Vexlo' }));
  secureWindow(mainWin);
  mainWin.loadFile(path.join(RENDERER, 'index.html'), pageOpts());
  mainWin.once('ready-to-show', () => { if (!hidden) { mainWin.show(); } });
  // Closing to the tray really closes the window (its page is freed from memory); showMain() builds it again on demand.
  mainWin.on('closed', () => { mainWin = null; });
  // A hidden/minimized window skips live updates (see broadcast); when it comes back it asks the list again.
  const resync = () => { if (mainWin && !mainWin.isDestroyed()) { mainWin.webContents.send('app:resync'); } };
  mainWin.on('show', resync);
  mainWin.on('restore', resync);
}

function showMain() {
  if (!mainWin) { createMainWindow(); return; }
  if (mainWin.isMinimized()) { mainWin.restore(); }
  mainWin.show();
  mainWin.focus();
}

/** A picture from the web as a data: address (max 1.5 MB, 15 s); '' when it cannot be had. */
async function thumbData(url) {
  const ac = new AbortController();
  const timer = setTimeout(() => ac.abort(), 15000);
  try {
    const res = await net.fetch(url, { signal: ac.signal, headers: { 'user-agent': DEFAULT_UA } });
    const type = String(res.headers.get('content-type') || '').split(';')[0].trim().toLowerCase();
    if (!res.ok || !/^image\/(jpeg|png|webp|gif|avif)$/.test(type)) { return ''; }
    const buf = Buffer.from(await res.arrayBuffer());
    return buf.length > 0 && buf.length <= 1.5 * 1024 * 1024 ? `data:${type};base64,${buf.toString('base64')}` : '';
  } catch { return ''; } finally { clearTimeout(timer); }
}

function openConfirm(id, { replaced = false } = {}) {
  const win = new BrowserWindow(baseOptions({
    width: 440, height: 260, useContentSize: true, resizable: false, minimizable: false, maximizable: false, alwaysOnTop: true,
    title: T('Thông tin tải xuống'),
  }));
  secureWindow(win);
  const wcId = win.webContents.id;
  confirmWins.set(wcId, { id, win, done: false, replaced });
  // Never leave the user with an empty window (or lose the download) if the dialog cannot be loaded: just start it.
  const fallbackStart = () => {
    const c = confirmWins.get(wcId);
    if (!c || c.done) { return; }
    c.done = true;
    try { manager.confirm(id, { start: true }); } catch { /* task already gone */ }
    if (!win.isDestroyed()) { win.close(); }
  };
  win.webContents.once('did-fail-load', fallbackStart);
  win.loadFile(path.join(RENDERER, 'confirm.html'), pageOpts()).catch(fallbackStart);
  // Show only once the page has reported its real height (no jump from a default size); fall back after a moment.
  const reveal = () => { if (!win.isDestroyed() && !win.isVisible()) { win.show(); win.focus(); } };
  win.once('ready-to-show', () => setTimeout(reveal, 350));
  win.webContents.on('ipc-message', (_e, channel, h) => {
    if (channel !== 'confirm:resize' || !Number.isFinite(h) || win.isDestroyed()) { return; }
    win.setContentSize(440, Math.max(200, Math.min(720, Math.round(h))));
    reveal();
  });
  win.webContents.once('did-finish-load', () => {
    manager.probeInfo(id).then(async (info) => {
      if (!info || win.isDestroyed()) { return; }
      const send = (extra) => { if (!win.isDestroyed()) { win.webContents.send('confirm:info', { ...info, ...extra, suggestedDir: categoryDir(info.filename || info.url, info.kind) }); } };
      send({});
      // A video's picture comes from another site: the window may not load it itself (CSP), so it is fetched here and handed over as data.
      if (info.media && info.media.thumbnail) {
        const thumb = await thumbData(info.media.thumbnail);
        if (thumb) { send({ media: { ...info.media, thumbnail: '', thumb } }); }
      }
    }).catch(() => {});
  });
  win.on('closed', () => {
    const c = confirmWins.get(wcId);
    confirmWins.delete(wcId);
    if (c && !c.done) { manager.remove(id).catch(() => {}); } // closing the window = cancel
  });
}

/** IDM-style small window that follows one download. Closing it only hides it; the download keeps going. */
/** Brings the window to the front ONCE, then it is a normal window: switching to another app covers it.
 *  (Turning "always on top" on and straight off raises the window without keeping it above everything.) */
function popOnTop(win) {
  if (!settings.progressFloat || win.isDestroyed()) { return; }
  win.setAlwaysOnTop(true, 'floating');
  win.setAlwaysOnTop(false);
  win.moveTop();
}

function openProgress(id, at) {
  if (!settings.progressWindow || !manager.get(id)) { return; }
  const existing = progressByTask.get(id);
  if (existing && !existing.isDestroyed()) { popOnTop(existing); existing.show(); existing.focus(); return; }
  const n = progressByTask.size % 6;
  const win = new BrowserWindow(baseOptions({
    width: 440, height: 210, useContentSize: true, resizable: false, minimizable: true, maximizable: false,
    title: T('Đang tải'), x: undefined, y: undefined,
  }));
  win.setMenu(null);
  secureWindow(win);
  const wcId = win.webContents.id;
  progressWins.set(wcId, { id, win });
  progressByTask.set(id, win);
  win.loadFile(path.join(RENDERER, 'progress.html'), pageOpts()).catch(() => { if (!win.isDestroyed()) { win.close(); } });
  win.once('ready-to-show', () => {
    if (at) { win.setPosition(at[0], at[1]); } else if (n) { const [x, y] = win.getPosition(); win.setPosition(x + n * 28, y + n * 28); }
    // Pop-up on: raised to the front once, without stealing keyboard focus. Off: a normal window, no raise.
    popOnTop(win);
    win.showInactive();
  });
  win.on('closed', () => { progressWins.delete(wcId); if (progressByTask.get(id) === win) { progressByTask.delete(id); } });
}

function broadcast(channel, data) {
  for (const w of BrowserWindow.getAllWindows()) {
    if (w.isDestroyed()) { continue; }
    // Nobody looks at a hidden or minimized main window: skip its progress traffic (it resyncs when shown again).
    if (w === mainWin && (channel === 'dl:update' || channel === 'dl:added') && (!w.isVisible() || w.isMinimized())) { continue; }
    w.webContents.send(channel, data);
  }
}

function buildTrayMenu() {
  if (!tray) { return; }
  tray.setContextMenu(Menu.buildFromTemplate([
    { label: T('Mở Vexlo'), click: showMain },
    { label: T('Tạm dừng tất cả'), click: () => manager.pauseAll() },
    { label: T('Tiếp tục tất cả'), click: () => manager.resumeAll() },
    { type: 'separator' },
    { label: T('Thoát'), click: () => { quitting = true; app.quit(); } },
  ]));
}

function createTray() {
  const src = fs.existsSync(TRAY_ICON) ? TRAY_ICON : ICON;
  if (!fs.existsSync(src)) { return; }
  // A dedicated, simpler glyph stays readable at 16-24 px; Electron picks the right size for the display scale.
  tray = new Tray(nativeImage.createFromPath(src).resize({ width: 20, height: 20, quality: 'best' }));
  tray.setToolTip('Vexlo');
  buildTrayMenu();
  tray.on('click', showMain);
}

// ------------------------------------------------------------------ IPC

function appInfo() {
  return {
    version: VERSION, port: settings.port, token: settings.token, apiOk: !!api && !apiError, apiError, extensionDir: EXT_DIR,
    platform: process.platform, defaultDir: settings.downloadDir, justUpdated,
  };
}

const taskPath = (id) => manager.get(id)?.state.path || '';
const ids = (v) => (Array.isArray(v) ? v : [v]).filter((x) => typeof x === 'string');

function registerIpc() {
  ipcMain.handle('dl:list', () => manager.list().filter((x) => !x.pending));
  ipcMain.handle('dl:add', (_e, o) => {
    const urls = (Array.isArray(o.urls) ? o.urls : []).map((u) => String(u).trim()).filter(Boolean);
    const out = []; const errors = [];
    for (const url of urls) {
      try {
        const kind = detectKind(url, o.kind);
        const name = urls.length === 1 && o.filename ? o.filename : undefined;
        const dir = o.dir || categoryDir(name || url, kind);
        out.push(manager.add({
          url, filename: name, dir, autoBase: settings.categorize && !o.dir && !name ? settings.downloadDir : '', quality: o.quality, connections: Number(o.connections) || settings.connections, start: o.start !== false,
        }));
      } catch (err) { errors.push({ url, error: err.message }); }
    }
    return { ids: out, errors };
  });
  ipcMain.handle('dl:pause', (_e, v) => Promise.all(ids(v).map((id) => manager.pause(id))).then(() => true));
  ipcMain.handle('dl:resume', (_e, v) => { ids(v).forEach((id) => manager.resume(id)); return true; });
  ipcMain.handle('dl:remove', (_e, v, deleteFile) => Promise.all(ids(v).map((id) => manager.remove(id, { deleteFile: !!deleteFile }))).then(() => true));
  ipcMain.handle('dl:taskLimit', (_e, v, kb) => manager.setTaskLimit(ids(v), kb));
  ipcMain.handle('dl:prioritize', (_e, v, mode) => manager.prioritize(ids(v), mode === 'bottom' ? 'bottom' : 'top'));
  ipcMain.handle('dl:pauseAll', () => manager.pauseAll().then(() => true));
  ipcMain.handle('dl:resumeAll', () => { manager.resumeAll(); return true; });
  ipcMain.handle('dl:clearDone', async () => {
    for (const t of manager.list()) { if (t.status === 'done') { await manager.remove(t.id); } }
    return true;
  });
  ipcMain.handle('dl:open', async (_e, id) => {
    const p = taskPath(id);
    if (!p || !fs.existsSync(p)) { return T('Không tìm thấy tệp (có thể đã bị xóa hoặc di chuyển)'); }
    return (await shell.openPath(p)) || '';
  });
  // Drag finished files out of Vexlo into another window (a browser upload box, Explorer, a chat...).
  ipcMain.on('dl:dragOut', (e, ids) => {
    const files = [...new Set((Array.isArray(ids) ? ids : [ids]).map((id) => taskPath(String(id))).filter((p) => p && fs.existsSync(p)))];
    if (!files.length) { return; }
    let icon = nativeImage.createFromPath(ICON);
    if (!icon.isEmpty()) { icon = icon.resize({ width: 32, height: 32 }); }
    try { e.sender.startDrag({ file: files[0], files, icon }); } catch { /* drag refused: nothing to do */ }
  });
  ipcMain.handle('dl:showInFolder', (_e, id) => {
    const p = taskPath(id);
    const st = manager.get(id)?.state;
    if (p && fs.existsSync(p)) { shell.showItemInFolder(p); }
    else if (st && fs.existsSync(st.dir)) { shell.openPath(st.dir); }
    return true;
  });
  ipcMain.handle('dl:openPage', (_e, id) => {
    const t = manager.get(id);
    const page = t && t.state.meta && t.state.meta.page;
    if (page && /^https?:\/\//i.test(page)) { shell.openExternal(page); return true; }
    return false;
  });
  ipcMain.handle('dl:refresh', (_e, idOrIds) => {
    const list = (Array.isArray(idOrIds) ? idOrIds : [idOrIds]).filter((x) => typeof x === 'string');
    let n = 0; let kept = 0;
    for (const id of list) {
      if (requestRefresh(id)) { n++; autoRefreshes.delete(id); }
      else if (manager.get(id)?.state.status === 'done') { kept++; } // finished and the file is still there
    }
    return { n, kept, waiting: n > 0 && !extensionAlive() };
  });
  // "Xem thử phần đã tải": open what an unfinished download has so far in the computer's own player.
  ipcMain.handle('dl:preview', async (_e, id) => {
    const r = await manager.preview(id).catch(() => ({ ok: false, reason: 'error' }));
    if (!r || !r.ok) { return { ok: false, reason: (r && r.reason) || 'error' }; }
    const err = await shell.openPath(r.path);
    return err ? { ok: false, reason: 'open', error: err } : { ok: true, done: !!r.done };
  });
  ipcMain.handle('dl:hash', async (e, id) => {
    const t = manager.get(id);
    const file = t && t.state.path;
    if (!file || !fs.existsSync(file)) { return false; }
    let expected = '';
    try { const c = clipboard.readText().trim().toLowerCase(); if (/^[0-9a-f]{64}$/.test(c)) { expected = c; } } catch { /* no clipboard */ }
    const hex = await new Promise((resolve) => {
      const h = crypto.createHash('sha256');
      fs.createReadStream(file).on('data', (d) => h.update(d)).on('error', () => resolve('')).on('end', () => resolve(h.digest('hex')));
    });
    if (!hex) { return false; }
    clipboard.writeText(hex);
    const win = BrowserWindow.fromWebContents(e.sender) || undefined;
    const verdict = !expected ? T('Mã đã được chép vào clipboard. Muốn so khớp, hãy sao chép mã gốc của nhà phát hành rồi chọn lại mục này.')
      : expected === hex ? T('Khớp với mã trong clipboard: tệp nguyên vẹn.') : T('KHÔNG khớp với mã trong clipboard: tệp có thể bị lỗi hoặc bị thay đổi.');
    await dialog.showMessageBox(win, { type: expected && expected !== hex ? 'warning' : 'info', title: 'SHA-256', message: path.basename(file), detail: `${hex}\n\n${verdict}`, buttons: [T('Đóng')] });
    return true;
  });
  ipcMain.handle('dl:copyLink', (_e, id) => { const t = manager.get(id); if (t) { clipboard.writeText(t.state.url); } return true; });

  ipcMain.handle('settings:get', () => settings);
  ipcMain.handle('settings:set', (_e, patch) => {
    const prev = settings;
    settings = clampSettings({ ...settings, ...patch });
    saveSettings();
    applySettings(prev);
    if (prev.language !== settings.language) {
      buildTrayMenu();
      if (mainWin && !mainWin.isDestroyed()) { mainWin.loadFile(path.join(RENDERER, 'index.html'), pageOpts()); }
    }
    broadcast('settings:changed', settings);
    return settings;
  });
  ipcMain.handle('app:info', () => appInfo());
  ipcMain.handle('update:check', () => checkUpdateNow());
  // "Check & repair": data files, download folder, the engine, the browser connection and the browser helper registration.
  ipcMain.handle('app:repair', async () => {
    const lines = describeHealth(await Health.healthCheck({ dir: app.getPath('userData') }));
    let problems = lines.length;
    try { if (manager) { manager.list(); } else { throw new Error('no engine'); } } catch { lines.push(T('Tiến trình tải ngầm không phản hồi: hãy khởi động lại Vexlo.')); problems++; }
    if (api && !apiError) { lines.push(T('Kết nối với trình duyệt sẵn sàng (cổng {p}).', { p: settings.port })); }
    else { lines.push(T('Kết nối với trình duyệt chưa sẵn sàng: {e}', { e: apiError || '' })); problems++; }
    registerNativeHost(); // writes the browser helper files and registry entries again: fixes a helper that points at an old install folder
    lines.push(T('Đã đăng ký lại cầu nối với trình duyệt.'));
    lines.push(problems ? T('Còn {n} việc cần bạn xem ở trên.', { n: problems }) : T('Mọi thứ đều ổn.'));
    return lines;
  });
  const releaseRepo = () => {
    const pub = ((require('../../package.json').build || {}).publish || [])[0] || {};
    return !pub.owner || /^YOUR_/.test(pub.owner) || !pub.repo ? null : pub;
  };
  ipcMain.handle('app:releaseNotes', () => {
    const pub = releaseRepo();
    if (!pub) { return false; }
    shell.openExternal(`https://github.com/${pub.owner}/${pub.repo}/releases/tag/v${VERSION}`);
    return true;
  });
  // The text of this version's GitHub release for the "What's new" window; null when it cannot be read.
  ipcMain.handle('app:whatsNew', async () => {
    const pub = releaseRepo();
    if (!pub) { return null; }
    try {
      const res = await net.fetch(`https://api.github.com/repos/${pub.owner}/${pub.repo}/releases/tags/v${VERSION}`, {
        headers: { Accept: 'application/vnd.github+json', 'User-Agent': 'Vexlo' }, signal: AbortSignal.timeout(8000),
      });
      if (!res.ok) { return null; }
      const j = await res.json();
      const text = plainNotes(j.body);
      return text ? { version: VERSION, text, url: j.html_url || '' } : null;
    } catch { return null; }
  });
  ipcMain.handle('app:exportLog', async (e) => {
    // One plain-text file the user can attach to a bug report. No pairing code and no download links in it.
    const lines = [];
    const safe = { ...settings, token: settings.token ? '(set)' : '' };
    lines.push(`Vexlo ${VERSION}`, `Electron ${process.versions.electron}, Chrome ${process.versions.chrome}, Node ${process.versions.node}`,
      `${process.platform} ${process.arch} ${require('os').release()}, locale ${app.getLocale()}, packaged ${app.isPackaged}`,
      `Browser connection: ${!!api && !apiError ? 'ready on port ' + settings.port : 'not ready ' + apiError}`, '', '== settings', JSON.stringify(safe, null, 2), '', '== downloads (status and error only)');
    const counts = {};
    for (const t of manager ? manager.list() : []) {
      counts[t.status] = (counts[t.status] || 0) + 1;
      if (t.status === 'error') { lines.push(`error: ${String(t.error || '').slice(0, 200)} (${t.kind})`); }
    }
    lines.push('count by status: ' + JSON.stringify(counts), '', '== connection log (last 150 events: retries, slow segments, engine stalls)');
    lines.push(...(netLog.length ? netLog.slice(-150) : ['(nothing reported)']), '', '== native-host.log (browser extension asking the app to start, last 40 lines)');
    try { lines.push(...fs.readFileSync(path.join(app.getPath('userData'), 'native-host.log'), 'utf8').split('\n').slice(-40)); } catch { lines.push('(no native-host.log: the extension never reached the app helper)'); }
    lines.push('', '== startup.log (last 60 lines)');
    try { lines.push(...fs.readFileSync(path.join(app.getPath('userData'), 'startup.log'), 'utf8').split('\n').slice(-60)); } catch { lines.push('(no startup.log)'); }
    lines.push('', '== update.log (last 200 lines)');
    try { lines.push(...fs.readFileSync(path.join(app.getPath('userData'), 'update.log'), 'utf8').split('\n').slice(-200)); } catch { lines.push('(no update.log)'); }
    const win = BrowserWindow.fromWebContents(e.sender);
    const r = await dialog.showSaveDialog(win, { defaultPath: path.join(app.getPath('desktop'), `vexlo-log-${VERSION}.txt`), filters: [{ name: 'Text', extensions: ['txt'] }] });
    if (r.canceled || !r.filePath) { return ''; }
    fs.writeFileSync(r.filePath, lines.join('\n'), 'utf8');
    return r.filePath;
  });
  // Save / load the download list (links, names, kind, original page) so it survives a reinstall or moves to another PC.
  ipcMain.handle('app:exportList', async (e) => {
    const items = manager.list().filter((t) => !t.pending).map((t) => ({
      url: t.url, filename: t.filename || '', kind: t.kind, page: (t.meta && t.meta.page) || '', status: t.status,
    }));
    if (!items.length) { return { count: 0 }; }
    const win = BrowserWindow.fromWebContents(e.sender);
    const r = await dialog.showSaveDialog(win, { defaultPath: path.join(app.getPath('desktop'), 'vexlo-downloads.json'), filters: [{ name: 'Vexlo list', extensions: ['json'] }] });
    if (r.canceled || !r.filePath) { return { count: 0 }; }
    fs.writeFileSync(r.filePath, JSON.stringify({ app: 'vexlo', version: VERSION, items }, null, 2), 'utf8');
    return { count: items.length, file: r.filePath };
  });
  ipcMain.handle('app:importList', async (e) => {
    const win = BrowserWindow.fromWebContents(e.sender);
    const r = await dialog.showOpenDialog(win, { properties: ['openFile'], filters: [{ name: 'Vexlo list / text', extensions: ['json', 'txt'] }] });
    if (r.canceled || !r.filePaths[0]) { return { canceled: true }; }
    let list = [];
    try { list = parseImportList(fs.readFileSync(r.filePaths[0], 'utf8').slice(0, 20 * 1024 * 1024)); } catch { return { added: 0, skipped: 0, total: 0, error: true }; }
    let added = 0;
    let skipped = 0;
    for (const it of list.slice(0, 2000)) {
      const kind = detectKind(it.url, it.kind);
      const dir = categoryDir(it.filename || it.url, kind);
      const dup = findDuplicate(manager.list(), { url: it.url, filename: it.filename, dir, page: it.page, kind }, { exists: fs.existsSync });
      if (dup && dup.type === 'active') { skipped++; continue; }
      try {
        manager.add({ url: it.url, filename: it.filename || undefined, kind, dir, autoBase: settings.categorize && !it.filename ? settings.downloadDir : '', connections: settings.connections, meta: it.page ? { page: it.page } : {}, start: true });
        added++;
      } catch { skipped++; }
    }
    return { added, skipped, total: list.length };
  });
  // "Lấy link từ trang": read a web page and list what it links to; the user ticks what to download.
  ipcMain.handle('grab:scan', async (_e, rawUrl) => {
    const url = String(rawUrl || '').trim();
    if (!/^https?:\/\//i.test(url)) { return { error: 'url' }; }
    const ac = new AbortController();
    const timer = setTimeout(() => ac.abort(), 25000);
    try {
      const res = await net.fetch(url, { signal: ac.signal, headers: { 'user-agent': DEFAULT_UA, accept: 'text/html,application/xhtml+xml,*/*;q=0.8' } });
      if (!res.ok) { return { error: 'http', status: res.status }; }
      const type = String(res.headers.get('content-type') || '');
      if (type && !/html|xml|text/i.test(type)) { return { error: 'notpage', type }; }
      const html = (await res.text()).slice(0, 12 * 1024 * 1024);
      const items = extractPageLinks(html, res.url || url).slice(0, 5000);
      return { ok: true, url: res.url || url, title: pageTitle(html), items };
    } catch (err) {
      return { error: ac.signal.aborted ? 'timeout' : 'net', message: err && err.message };
    } finally { clearTimeout(timer); }
  });
  ipcMain.handle('grab:add', (_e, o) => {
    const page = String((o && o.page) || '');
    const list = (Array.isArray(o && o.items) ? o.items : []).slice(0, 1000);
    let added = 0; let skipped = 0;
    for (const it of list) {
      const url = String((it && it.url) || '');
      if (!/^https?:\/\//i.test(url)) { skipped++; continue; }
      const kind = detectKind(url, undefined);
      const dir = categoryDir(url, kind);
      const dup = findDuplicate(manager.list(), { url, dir, kind }, { exists: fs.existsSync });
      if (dup && dup.type === 'active') { skipped++; continue; }
      try {
        manager.add({ url, kind, dir, autoBase: settings.categorize ? settings.downloadDir : '', headers: page ? { referer: page } : {}, connections: settings.connections, meta: page ? { page, referer: page } : {}, start: true });
        added++;
      } catch { skipped++; }
    }
    return { added, skipped };
  });
  // Windows Defender scan of one downloaded file (report only: nothing is removed without the user deciding).
  ipcMain.handle('dl:extract', async (_e, id, password) => {
    const t = manager.get(id);
    const file = t && t.state.path;
    if (!file || !fs.existsSync(file) || !isArchive(file)) { return { ok: false, error: 'not an archive' }; }
    const pw = typeof password === 'string' ? password.slice(0, 256) : '';
    const r = await runExtract(file, { password: pw });
    if (r.ok) { return r; }
    // An encrypted archive: the main window asks for the password (again, when the one given was wrong). Anything else is shown in the extraction window.
    if (r.reason === 'password') { return { ok: false, needPassword: true, wrongPassword: !!pw, handled: true }; }
    return { ...r, handled: true };
  });
  // Preview of what is inside an archive (names and sizes), before choosing where to extract it.
  ipcMain.handle('archive:list', async (_e, id, password) => {
    const t = manager.get(id);
    const file = t && t.state.path;
    if (!file || !fs.existsSync(file) || !isArchive(file)) { return { ok: false, error: 'not an archive' }; }
    const pw = typeof password === 'string' ? password.slice(0, 256) : '';
    const c = entriesCommand(file, { password: pw, toolDir: settings.extractToolDir });
    if (!c) { return { ok: false, reason: 'password', needPassword: true }; }
    return new Promise((resolve) => {
      const child = execFile(c.exe, c.args, { timeout: 90 * 1000, windowsHide: true, maxBuffer: 256 * 1024 * 1024 }, (err, out, errOut) => {
        if (err && !(err.code === 1 && c.name !== 'tar')) {
          const msg = String(errOut || out || err.message || '');
          const reason = explainExtractFailure([{ name: c.name, code: err.code, msg }]);
          return resolve({ ok: false, reason, needPassword: reason === 'password', wrongPassword: reason === 'password' && !!pw });
        }
        const all = parseListedEntries(c.name, out);
        const files = all.filter((x) => !x.dir);
        const shown = all.slice(0, 1000).map((x) => ({ name: x.name, size: x.size, dir: x.dir }));
        resolve({
          ok: true, tool: c.name, count: files.length, folders: all.length - files.length, total: files.reduce((n, x) => n + x.size, 0),
          sizes: c.name !== 'tar', encrypted: all.some((x) => x.encrypted), entries: shown, more: Math.max(0, all.length - shown.length),
          defaultDir: path.dirname(file), subName: path.basename(extractDirFor(file)),
        });
      });
      if (child.stdin) { child.stdin.on('error', () => {}); child.stdin.end(); }
    });
  });
  // Extract into a folder chosen by the user ("dest"); `sub` puts everything in a new folder named after the archive.
  ipcMain.handle('archive:extract', async (_e, id, o) => {
    const t = manager.get(id);
    const file = t && t.state.path;
    if (!file || !fs.existsSync(file) || !isArchive(file)) { return { ok: false, error: 'not an archive' }; }
    const base = String((o && o.dest) || '').trim() || path.dirname(file);
    if (!path.isAbsolute(base)) { return { ok: false, error: 'bad folder' }; }
    const dest = o && o.sub ? extractDirIn(file, base) : base;
    const pw = o && typeof o.password === 'string' ? o.password.slice(0, 256) : '';
    const r = await runExtract(file, { password: pw, dest });
    if (r.ok) { return r; }
    if (r.reason === 'password') { return { ok: false, needPassword: true, wrongPassword: !!pw, handled: true }; }
    return { ...r, handled: true };
  });
  // yt-dlp: version / install / update (the program comes from github.com/yt-dlp/yt-dlp releases)
  ipcMain.handle('ytdlp:status', async () => {
    const v = await ytdlp.ytdlpVersion(toolsDir());
    return { installed: !!v, version: v };
  });
  ipcMain.handle('ytdlp:update', async () => {
    try {
      await ytdlp.ensureYtdlp(toolsDir(), { force: true });
      const v = await ytdlp.ytdlpVersion(toolsDir());
      return { ok: !!v, version: v };
    } catch (err) { return { ok: false, error: String((err && err.message) || err) }; }
  });
  ipcMain.handle('stats:get', () => (stats ? stats.summary() : null));
  ipcMain.handle('stats:reset', () => { if (stats) { stats.reset(); } return true; });
  ipcMain.handle('extract:get', (e) => { const j = extractJobs.get(e.sender.id); return j ? j.state : null; });
  ipcMain.handle('extract:cancel', (e) => {
    const j = extractJobs.get(e.sender.id);
    if (j) { j.cancelled = true; try { if (j.child) { j.child.kill(); } } catch { /* already gone */ } }
    return true;
  });
  ipcMain.handle('extract:folder', (e) => {
    const j = extractJobs.get(e.sender.id);
    if (!j) { return false; }
    if (j.state.phase === 'done' && j.dest) { shell.openPath(j.dest); } else { shell.showItemInFolder(j.file); }
    return true;
  });
  ipcMain.handle('extract:close', (e) => { const j = extractJobs.get(e.sender.id); if (j && !j.win.isDestroyed()) { j.win.close(); } return true; });
  ipcMain.handle('dl:scan', async (e, id) => {
    const t = manager.get(id);
    const file = t && t.state.path;
    if (!file || !fs.existsSync(file)) { return { ok: false, handled: false }; }
    const win = BrowserWindow.fromWebContents(e.sender) || undefined;
    // When Defender cannot do it, say why and offer to open the folder so another antivirus can scan the file.
    const fail = async (detail) => {
      const r = await dialog.showMessageBox(win, {
        type: 'info', title: T('Quét virus'), message: T('Windows Defender không quét được tệp này'), detail,
        buttons: [T('Mở thư mục chứa tệp'), T('Đóng')], defaultId: 1, cancelId: 1, noLink: true,
      });
      if (r.response === 0) { shell.showItemInFolder(file); }
      return { ok: false, handled: true };
    };
    const exe = path.join(process.env.ProgramFiles || 'C:\\Program Files', 'Windows Defender', 'MpCmdRun.exe');
    if (process.platform !== 'win32' || !fs.existsSync(exe)) {
      return fail(T('Không tìm thấy Windows Defender trên máy này. Hãy mở thư mục chứa tệp và quét bằng phần mềm diệt virus bạn đang dùng.'));
    }
    const code = await new Promise((resolve) => {
      execFile(exe, ['-Scan', '-ScanType', '3', '-File', file, '-DisableRemediation'], { timeout: 10 * 60 * 1000, windowsHide: true }, (err) => resolve(err ? (typeof err.code === 'number' ? err.code : -1) : 0));
    });
    if (code === 0) { return { ok: true, clean: true }; }
    if (code === 2) { return { ok: true, clean: false }; }
    return fail(T('Windows Defender đang bị tắt hoặc không phản hồi (mã lỗi {c}). Hãy bật lại Windows Defender, hoặc mở thư mục chứa tệp và quét bằng phần mềm diệt virus bạn đang dùng.', { c: code }));
  });
  ipcMain.handle('update:status', () => updStatus);
  ipcMain.handle('update:install', () => { if (updater && updStatus.state === 'ready') { applyUpdateNow(); } return true; });
  ipcMain.handle('app:openExtensionFolder', () => shell.openPath(EXT_DIR));
  ipcMain.handle('dialog:chooseFolder', async (e, defaultPath) => {
    const win = BrowserWindow.fromWebContents(e.sender);
    const r = await dialog.showOpenDialog(win, { properties: ['openDirectory', 'createDirectory'], defaultPath: defaultPath || settings.downloadDir });
    return r.canceled ? '' : r.filePaths[0];
  });

  // confirmation window
  ipcMain.handle('confirm:get', (e) => {
    const c = confirmWins.get(e.sender.id);
    if (!c) { return null; }
    const t = manager.get(c.id);
    if (!t) { return null; }
    const snap = manager.snapshot(t);
    return { ...snap, suggestedDir: snap.dir, probing: true, replaced: !!c.replaced };
  });
  // "when everything is finished" + its countdown window
  ipcMain.handle('after:get', () => afterAll);
  ipcMain.handle('after:set', (_e, v) => setAfterAll(v));
  ipcMain.handle('after:countdown', (e) => (countdownWin && e.sender.id === countdownWin.webContents.id ? { action: afterAll, seconds: 60 } : null));
  ipcMain.handle('after:now', (e) => { if (countdownWin && e.sender.id === countdownWin.webContents.id) { runAfterAction(); } return true; });
  ipcMain.handle('after:cancel', (e) => {
    if (countdownWin && e.sender.id === countdownWin.webContents.id) { const w = countdownWin; setAfterAll('none'); if (!w.isDestroyed()) { w.close(); } }
    return true;
  });

  // progress window
  ipcMain.handle('progress:get', (e) => {
    const c = progressWins.get(e.sender.id);
    const t = c && manager.get(c.id);
    return t ? manager.snapshot(t) : null;
  });
  ipcMain.handle('progress:close', (e) => {
    const c = progressWins.get(e.sender.id);
    if (c && !c.win.isDestroyed()) { c.win.close(); }
    return true;
  });
  ipcMain.handle('confirm:check', (_e, o) => dupNote(String((o && o.filename) || ''), String((o && o.dir) || '')));
  ipcMain.handle('confirm:resolve', async (e, res) => {
    const c = confirmWins.get(e.sender.id);
    if (!c) { return false; }
    c.done = true;
    const action = res && res.action;
    if (action === 'cancel') { await manager.remove(c.id); }
    else {
      manager.update(c.id, { filename: res.filename, dir: res.dir, quality: res.quality, connections: res.connections });
      manager.confirm(c.id, { start: action === 'start' });
      if (action === 'start') { openProgress(c.id); }
    }
    if (res && res.dontAsk) { settings = clampSettings({ ...settings, confirm: false }); saveSettings(); broadcast('settings:changed', settings); }
    if (!c.win.isDestroyed()) { c.win.close(); }
    return true;
  });
}

// ------------------------------------------------------------------ download schedule + "when everything is finished"

const schedState = {};
function runSchedule() {
  if (!manager) { return; }
  applyLimit();
  if (settings.proxyMode === 'system' && ++proxyTick % 15 === 0) { applyProxy(); } // the system proxy can change (VPN on/off)
  const acts = dueActions(new Date(), {
    enabled: settings.scheduleEnabled, start: settings.scheduleStart, stop: settings.scheduleStop, days: settings.scheduleDays,
  }, schedState);
  for (const a of acts) {
    if (a === 'start') {
      let n = 0;
      for (const t of manager.list()) { if (!t.pending && t.status === 'paused') { manager.resume(t.id); n++; } }
      note(T('Lịch tải: bắt đầu'), n ? T('Đang tải {n} tệp đã hẹn.', { n }) : T('Không có tệp nào đang chờ.'));
    } else {
      manager.pauseAll();
      note(T('Lịch tải: đã dừng'), T('Các tệp đang tải được tạm dừng theo giờ đã hẹn.'));
    }
  }
}
function note(title, body) {
  if (settings.notify && Notification.isSupported()) { new Notification({ title, body, silent: true }).show(); }
}

const AFTER_ACTIONS = ['none', 'shutdown', 'sleep', 'hibernate', 'exit'];
let afterAll = 'none'; // chosen once; one single countdown appears when the LAST file has finished
let afterArmed = 0;    // downloads that finished since it was chosen (choosing it while idle must not fire at once)
let afterTimer = null;
let countdownWin = null;

function setAfterAll(v) {
  afterAll = AFTER_ACTIONS.includes(v) ? v : 'none';
  afterArmed = 0;
  clearTimeout(afterTimer);
  afterTimer = null;
  broadcast('after:changed', afterAll);
  return afterAll;
}
const stillBusy = () => manager.list().some((t) => !t.pending && (t.status === 'downloading' || t.status === 'queued'));

function checkAfterAll() {
  if (afterAll === 'none' || afterArmed === 0 || countdownWin || !manager) { return; }
  if (stillBusy()) { clearTimeout(afterTimer); afterTimer = null; return; }
  if (afterTimer) { return; }
  // Wait a moment: the next queued file may be about to start, and that must not trigger the action.
  afterTimer = setTimeout(() => { afterTimer = null; if (afterAll !== 'none' && !stillBusy()) { openCountdown(); } }, 4000);
}

function openCountdown() {
  if (countdownWin && !countdownWin.isDestroyed()) { return; }
  const win = new BrowserWindow(baseOptions({
    width: 400, height: 170, useContentSize: true, resizable: false, minimizable: false, maximizable: false, alwaysOnTop: true, title: 'Vexlo',
  }));
  win.setMenu(null);
  secureWindow(win);
  countdownWin = win;
  win.loadFile(path.join(RENDERER, 'countdown.html'), pageOpts()).catch(() => { runAfterAction(); });
  win.once('ready-to-show', () => { win.show(); win.focus(); });
  win.on('closed', () => { if (countdownWin === win) { countdownWin = null; if (!win.__acting) { setAfterAll('none'); } } }); // closing = cancel
}

function runAfterAction() {
  const action = afterAll;
  if (countdownWin && !countdownWin.isDestroyed()) { countdownWin.__acting = true; countdownWin.close(); }
  setAfterAll('none');
  if (action === 'exit') { quitting = true; app.quit(); return; }
  if (process.platform !== 'win32') { return; }
  if (action === 'shutdown') { execFile('shutdown', ['/s', '/t', '5'], { windowsHide: true }, () => {}); }
  else if (action === 'hibernate') { execFile('shutdown', ['/h'], { windowsHide: true }, () => {}); }
  else if (action === 'sleep') { execFile('rundll32.exe', ['powrprof.dll,SetSuspendState', '0', '1', '0'], { windowsHide: true }, () => {}); }
}

// ---- automatic retry when the network drops (Wi-Fi off, server restarting): try again later instead of staying failed
const retryState = new Map(); // id -> { n, timer }
const TRANSIENT = /ENOTFOUND|ECONNRESET|ECONNREFUSED|ECONNABORTED|ETIMEDOUT|EAI_AGAIN|ENETUNREACH|ENETDOWN|EHOSTUNREACH|EPIPE|socket hang up|timeout|ngắt sớm|HTTP 5\d\d|HTTP 429|HTTP 408/i;
const RETRY_DELAYS = [15, 30, 60, 120, 300, 300, 600, 600]; // seconds, then give up and leave the error visible

function maybeAutoRetry(s) {
  if (!manager || s.status !== 'error' || !TRANSIENT.test(String(s.error || ''))) { return; }
  const st = retryState.get(s.id) || { n: 0, timer: null };
  retryState.set(s.id, st);
  if (st.timer || st.n >= RETRY_DELAYS.length) { return; }
  const arm = (seconds) => {
    st.timer = setTimeout(() => {
      st.timer = null;
      const t = manager && manager.get(s.id);
      if (!t || !t.state || t.state.status !== 'error') { return; } // user paused/removed it or it recovered
      if (!net.isOnline()) { arm(10); return; } // still offline: look again soon without using up an attempt
      st.n++;
      manager.resume(s.id);
    }, seconds * 1000);
  };
  arm(RETRY_DELAYS[st.n]);
}
// After sleep / hibernate the connections are dead: failed downloads get a fresh start at once instead of waiting out their delay.
function retryAfterWake() {
  if (!manager) { return; }
  for (const t of manager.list()) {
    if (t.status === 'error' && TRANSIENT.test(String(t.error || ''))) { forgetRetry(t.id); setTimeout(() => { const c = manager && manager.get(t.id); if (c && c.state.status === 'error') { manager.resume(t.id); } }, 5000); }
  }
}
function forgetRetry(id) { const st = retryState.get(id); if (st && st.timer) { clearTimeout(st.timer); } retryState.delete(id); }

let stats = null; // totals for the statistics window (created once the app is ready)
const netLog = []; // recent connection problems / stalls reported by the engine, shown in the exported log
function wireManager() {
  const throttle = new Map();
  manager.on('update', (s) => {
    if (s.pending) { return; }
    const now = Date.now();
    if (s.status === 'downloading' && now - (throttle.get(s.id) || 0) < 200) { return; }
    throttle.set(s.id, now);
    broadcast('dl:update', s);
    if (s.status !== 'downloading') { checkAfterAll(); }
  });
  manager.on('added', (s) => { if (!s.pending) { broadcast('dl:added', s); } });
  manager.on('removed', (s) => { throttle.delete(s.id); forgetRetry(s.id); broadcast('dl:removed', s); checkAfterAll(); });
  manager.on('done', (s) => {
    forgetRetry(s.id);
    try {
      let host = '';
      try { host = new URL(s.url).hostname.replace(/^www\./, ''); } catch { /* no host */ }
      if (stats) { stats.record({ bytes: Math.max(s.size || 0, s.downloaded || 0), host, type: categoryOf(s.filename || s.url, s.kind) }); }
    } catch { /* statistics never get in the way of a download */ }
    broadcast('dl:update', s);
    if (afterAll !== 'none') { afterArmed++; checkAfterAll(); }
    if (settings.autoExtract && s.path && s.kind === 'file' && isArchive(s.path)) { runExtract(s.path, { auto: true }); }
    if (settings.notify && Notification.isSupported()) {
      const n = new Notification({ title: T('Đã tải xong'), body: s.filename, silent: false });
      n.on('click', () => { if (s.path) { shell.showItemInFolder(s.path); } });
      n.show();
    }
  });
  manager.on('error', (s) => { broadcast('dl:update', s); maybeAutoRetry(s); maybeAutoRefreshLink(s); checkAfterAll(); });
  manager.on('warn', (e) => { netLog.push(`${new Date().toISOString().slice(11, 19)} ${String((e && e.message) || e).slice(0, 300)}`); if (netLog.length > 300) { netLog.splice(0, netLog.length - 300); } });
}

// ------------------------------------------------------------------ lifecycle

/** The app used to be called ZapGet (earlier SwiftGet): carry its settings (and pairing code) and download list over once. */
function migrateOldData() {
  try {
    const dst = app.getPath('userData');
    const base = path.dirname(dst);
    if (fs.existsSync(path.join(dst, 'settings.json'))) { return; }
    for (const old of ['ZapGet', 'zapget', 'SwiftGet', 'swiftget']) {
      const src = path.join(base, old);
      if (src === dst || !fs.existsSync(path.join(src, 'settings.json'))) { continue; }
      fs.mkdirSync(dst, { recursive: true });
      for (const f of ['settings.json', 'downloads.json']) { if (fs.existsSync(path.join(src, f))) { fs.copyFileSync(path.join(src, f), path.join(dst, f)); } }
      return;
    }
  } catch { /* start fresh */ }
}

/** Updates come from the GitHub release of this project (see docs/PUBLISHING.md). Never fatal: no updater, no network, dev run. */
// ------------------------------------------------------------------ updates

function updLog(m) {
  try { fs.appendFileSync(path.join(app.getPath('userData'), 'update.log'), `${new Date().toISOString()} ${m}\n`); } catch { /* ignore */ }
}

let updater = null;
let updStatus = { state: 'idle', version: '', message: '' }; // idle | checking | available | downloading | ready | latest | error | dev
function setUpd(patch) {
  updStatus = { ...updStatus, ...patch };
  broadcast('update:status', updStatus);
}

function getUpdater() {
  if (updater) { return updater; }
  const { autoUpdater } = require('electron-updater');
  // Everything the updater does is written to update.log (next to settings.json) so a failed update can be diagnosed.
  updLog(`running ${VERSION}`);
  const log = updLog;
  autoUpdater.on('checking-for-update', () => { log('checking'); setUpd({ state: 'checking', message: '' }); });
  autoUpdater.on('update-available', (i) => { log('update available: ' + i.version); setUpd({ state: 'downloading', version: i.version }); });
  autoUpdater.on('update-not-available', (i) => { log('no update (latest ' + i.version + ')'); setUpd({ state: 'latest', version: i.version }); });
  autoUpdater.on('download-progress', (p) => { setUpd({ state: 'downloading', message: String(Math.round(p.percent)) }); });
  autoUpdater.autoInstallOnAppQuit = false; // the app lives in the tray and never "quits" by itself: we install on our own below
  autoUpdater.on('update-downloaded', (i) => {
    log('downloaded ' + i.version);
    setUpd({ state: 'ready', version: i.version });
    if (settings.autoUpdate) { installWhenIdle(); }
  });
  autoUpdater.on('error', (e) => { const m = String(e && e.message || e).split('\n')[0]; log('ERROR: ' + m); setUpd({ state: 'error', message: m }); });
  updater = autoUpdater;
  return updater;
}

const UPDATED_FILE = () => path.join(app.getPath('userData'), 'updated.json');
let installTimer = null;
let installing = false;

/** Waits until nothing is downloading (a restart would interrupt it), then installs. Checks every 15 s. */
function installWhenIdle() {
  if (installTimer || installing) { return; }
  let logged = false;
  const tick = () => {
    const busy = manager && manager.list().some((t) => t.status === 'downloading' || t.status === 'queued');
    if (busy) { if (!logged) { updLog('waiting for active downloads to finish'); logged = true; } return; }
    clearInterval(installTimer);
    installTimer = null;
    applyUpdateNow();
  };
  installTimer = setInterval(tick, 15000);
  tick();
}

/** The app window disappears while the silent installer works: a tiny separate window (PowerShell) keeps saying so
 *  until the new Vexlo is running again, so nobody thinks the app crashed. Best effort: failures are ignored. */
function showInstallSplash(version) {
  if (process.platform !== 'win32') { return; }
  try {
    const ps1 = path.join(app.getPath('userData'), 'updating.ps1');
    fs.writeFileSync(ps1, [
      'param([string]$Title,[string]$Msg,[int]$OwnerPid,[string]$ProcName)',
      'Add-Type -AssemblyName System.Windows.Forms',
      'Add-Type -AssemblyName System.Drawing',
      '$f = New-Object System.Windows.Forms.Form',
      '$f.Text = $Title; $f.Size = New-Object System.Drawing.Size(400,130); $f.StartPosition = "CenterScreen"',
      '$f.FormBorderStyle = "FixedDialog"; $f.ControlBox = $false; $f.TopMost = $true; $f.ShowInTaskbar = $false',
      '$f.BackColor = [System.Drawing.Color]::FromArgb(27,30,34); $f.ForeColor = [System.Drawing.Color]::White',
      '$l = New-Object System.Windows.Forms.Label; $l.Text = $Msg; $l.Location = New-Object System.Drawing.Point(16,14); $l.Size = New-Object System.Drawing.Size(360,44)',
      '$f.Controls.Add($l)',
      '$b = New-Object System.Windows.Forms.ProgressBar; $b.Style = "Marquee"; $b.MarqueeAnimationSpeed = 30; $b.Location = New-Object System.Drawing.Point(16,68); $b.Size = New-Object System.Drawing.Size(360,14)',
      '$f.Controls.Add($b)',
      '$t0 = Get-Date',
      '$tm = New-Object System.Windows.Forms.Timer; $tm.Interval = 700',
      '$tm.Add_Tick({',
      '  $s = ((Get-Date) - $t0).TotalSeconds',
      '  $old = Get-Process -Id $OwnerPid -ErrorAction SilentlyContinue',
      '  $new = Get-Process -Name $ProcName -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $OwnerPid }',
      '  if (($s -gt 4 -and -not $old -and $new) -or $s -gt 240) { $tm.Stop(); $f.Close() }',
      '})',
      '$tm.Start()',
      '[void]$f.ShowDialog()',
    ].join('\r\n'), 'utf8');
    const child = require('child_process').spawn('powershell.exe', [
      '-NoProfile', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-File', ps1,
      '-Title', T('Cập nhật Vexlo'),
      '-Msg', T('Đang cài bản {v}. Vexlo sẽ tự mở lại sau khoảng một phút, bạn không cần làm gì.', { v: version }),
      '-OwnerPid', String(process.pid), '-ProcName', path.basename(process.execPath, '.exe'),
    ], { detached: true, stdio: 'ignore' }); // not windowsHide: that flag would hide the form as well; -WindowStyle Hidden hides the console
    child.unref();
  } catch { /* no splash: the update still installs */ }
}

/** Tells the user why the app is about to restart, stops the engine cleanly, then runs the installer silently. */
async function applyUpdateNow() {
  if (installing || !updater || updStatus.state !== 'ready') { return; }
  installing = true;
  const v = updStatus.version;
  updLog('installing ' + v);
  try { fs.writeFileSync(UPDATED_FILE(), JSON.stringify({ from: VERSION, to: v })); } catch { /* ignore */ }
  broadcast('update:restarting', { version: v });
  if (Notification.isSupported()) {
    new Notification({ title: T('Vexlo đang cập nhật'), body: T('Đang cập nhật lên bản {v}. Vexlo sẽ tự khởi động lại sau vài giây.', { v }), silent: true }).show();
  }
  await new Promise((ok) => setTimeout(ok, 4000)); // time to read the message
  try {
    if (manager) { const m = manager; await m.shutdown(); manager = null; }
    if (api) { await api.close().catch(() => {}); api = null; }
  } catch { /* going down anyway */ }
  quitting = true;
  showInstallSplash(v);
  updLog('quitAndInstall');
  updater.quitAndInstall(true, true); // silent installer (no wizard), start Vexlo again afterwards
}

/** After a restart caused by an update: remember it once so the window can say "updated to x". */
let justUpdated = null;
function readJustUpdated() {
  try {
    const j = JSON.parse(fs.readFileSync(UPDATED_FILE(), 'utf8'));
    fs.unlinkSync(UPDATED_FILE());
    if (j && j.to === VERSION) { justUpdated = j; }
  } catch { /* no update happened */ }
}

/** Manual "check for updates": resolves with the final state (latest / downloading / ready / error / dev). */
async function checkUpdateNow() {
  if (!app.isPackaged) { setUpd({ state: 'dev', message: '' }); return updStatus; }
  try {
    const u = getUpdater();
    // The updater has no deadline of its own: a stalled connection (or an earlier check that never ended) would leave "checking" forever.
    let timer;
    const deadline = new Promise((_, no) => { timer = setTimeout(() => no(new Error('timeout')), 40000); });
    let r;
    try { r = await Promise.race([u.checkForUpdates(), deadline]); } finally { clearTimeout(timer); }
    if (r && r.updateInfo && updStatus.state === 'checking') { setUpd({ state: 'latest', version: r.updateInfo.version }); }
  } catch (e) {
    const raw = String(e && e.message || e).split('\n')[0];
    updLog('check failed: ' + raw);
    let message = raw;
    if (raw === 'timeout') {
      // say what is wrong: ask GitHub directly whether it answers and which version is newest
      try {
        const ctl = new AbortController();
        const t = setTimeout(() => ctl.abort(), 15000);
        const res = await fetch('https://api.github.com/repos/sonnguyen-2000/vexlo/releases/latest', { signal: ctl.signal, headers: { 'user-agent': 'Vexlo' } });
        clearTimeout(t);
        const j = await res.json();
        const latest = String(j.tag_name || '').replace(/^v/, '');
        updLog('github says latest ' + latest + ' (status ' + res.status + ')');
        message = latest && latest !== VERSION
          ? T('Có bản {v} trên GitHub nhưng không tải được thông tin cập nhật. Tải bản cài mới từ trang Releases của dự án.', { v: latest })
          : T('Quá thời gian chờ khi kiểm tra cập nhật. Thử lại sau.');
      } catch (e2) {
        updLog('github unreachable: ' + String(e2 && e2.message || e2));
        message = T('Không kết nối được GitHub (mạng, proxy hoặc tường lửa). Thử lại sau.');
      }
    }
    setUpd({ state: 'error', message });
  }
  return updStatus;
}

function startAutoUpdate() {
  if (!app.isPackaged || !settings.autoUpdate) { return; }
  try {
    const u = getUpdater();
    const check = () => { if (settings.autoUpdate) { u.checkForUpdates().catch(() => {}); } };
    setTimeout(check, 20000);
    setInterval(check, 4 * 3600 * 1000);
  } catch { /* electron-updater not installed */ }
}

/** Small start-up trace (startup.log next to settings.json): shows whether a copy started by the browser helper got going, or why it stopped. */
function slog(msg) {
  try {
    const f = path.join(app.getPath('userData'), 'startup.log');
    try { if (fs.statSync(f).size > 60000) { fs.writeFileSync(f, ''); } } catch { /* new file */ }
    fs.appendFileSync(f, `${new Date().toISOString()} pid ${process.pid} ${msg}\n`);
  } catch { /* best effort */ }
}

/** True when the browser helper started us through Explorer (it cannot pass --hidden) and left a fresh flag file. Reading it removes it. */
function startedHiddenByHelper() {
  try {
    const f = path.join(app.getPath('userData'), 'start-hidden.flag');
    const age = Date.now() - Number(fs.readFileSync(f, 'utf8'));
    fs.rmSync(f, { force: true });
    return age >= 0 && age < 90000;
  } catch { return false; }
}

// ------------------------------------------------------------------ start-up guard, recovery window, self-check
let startedOk = false;
let recWin = null;
let startWatch = null;

/** Each result of a check as one readable line. */
function describeHealth(results) {
  const lines = [];
  for (const r of results) {
    if (r.id === 'settings.json' && !r.ok) { lines.push(T('Tệp cài đặt bị hỏng: đã cất sang một bên và dùng cài đặt mặc định.')); }
    else if (r.id === 'downloads.json' && !r.ok) { lines.push(T('Danh sách tải bị hỏng: đã cất sang một bên (bản sao vẫn nằm trong thư mục dữ liệu).')); }
    else if (r.id === 'download-folder' && !r.ok) { lines.push(T('Thư mục tải không truy cập được: {f}. Kiểm tra ổ đĩa hoặc chọn thư mục khác trong Cài đặt.', { f: r.detail })); }
    else if (r.id === 'stale-flag') { lines.push(T('Đã dọn một tệp đánh dấu cũ.')); }
  }
  return lines;
}

function lastStartupLog(n) { try { return fs.readFileSync(path.join(app.getPath('userData'), 'startup.log'), 'utf8').trim().split('\n').slice(-n).join('\n'); } catch { return ''; } }

/** A small window that works even when the normal start-up is stuck: check for a new version, reset the settings, open the data folder. */
function openRecovery() {
  if (startedOk || recWin) { return; }
  slog('start-up is taking too long: opening the recovery window');
  try {
    recWin = new BrowserWindow(baseOptions({ width: 560, height: 520, title: 'Vexlo', resizable: false }));
    secureWindow(recWin);
    recWin.loadFile(path.join(RENDERER, 'recovery.html'), pageOpts());
    recWin.once('ready-to-show', () => { if (recWin) { recWin.show(); } });
    recWin.on('closed', () => { recWin = null; });
  } catch (e) { slog('recovery window failed: ' + (e && e.message || e)); }
}

function registerRecoveryIpc() {
  ipcMain.handle('rec:do', async (_e, action) => {
    const dir = app.getPath('userData');
    switch (action) {
      case 'info':
        return {
          log: lastStartupLog(8), update: updStatus,
          text: {
            title: T('Vexlo đang khởi động chậm hoặc bị kẹt'),
            body: T('Bạn vẫn có thể cập nhật lên bản mới (thường là cách sửa nhanh nhất) hoặc đặt lại cài đặt. Dữ liệu và danh sách tải không bị xóa.'),
            update: T('Kiểm tra cập nhật'), install: T('Cài bản mới'), repair: T('Kiểm tra & sửa lỗi'), reset: T('Đặt lại cài đặt'), folder: T('Mở thư mục dữ liệu'), restart: T('Khởi động lại'),
            checking: T('Đang kiểm tra bản mới…'), downloading: T('Đang tải bản mới…'), ready: T('Đã tải xong bản'), latest: T('Bạn đang dùng bản mới nhất.'), error: T('Không kiểm tra được'), dev: T('Bản chạy thử không có cập nhật.'),
          },
        };
      case 'update': return checkUpdateNow();
      case 'install': applyUpdateNow(); return true;
      case 'repair': return describeHealth(await Health.healthCheck({ dir })).concat(T('Đã kiểm tra xong.'));
      case 'reset': { // the old file is kept next to it, never deleted
        try { fs.renameSync(path.join(dir, 'settings.json'), path.join(dir, `settings.json.old-${Date.now()}`)); } catch { /* none to move */ }
        app.relaunch(); app.exit(0); return true;
      }
      case 'folder': shell.openPath(dir); return true;
      case 'restart': app.relaunch(); app.exit(0); return true;
      default: return false;
    }
  });
}

function main() {
  slog(`start v${VERSION} args=${process.argv.slice(1).join(' ') || '-'}`);
  if (!app.requestSingleInstanceLock()) { slog('another copy is running (single-instance lock): exiting'); app.quit(); return; }
  app.on('second-instance', (_e, argv) => { if (!(argv || []).includes('--hidden') && !startedHiddenByHelper()) { showMain(); } });
  app.setAppUserModelId('dev.vexlo.app');
  Menu.setApplicationMenu(null);

  app.whenReady().then(async () => {
    slog('ready');
    const dataDir = app.getPath('userData');
    const safeMode = Health.previousStartFailed(dataDir);
    if (safeMode) { slog('the previous start did not finish: checking the data first (safe mode)'); }
    Health.markStarting(dataDir, process.pid);
    registerRecoveryIpc(); // first: it has to work even if everything after this gets stuck
    startWatch = setTimeout(openRecovery, 15000);
    const health = await Health.healthCheck({ dir: dataDir, checkFolder: false }); // a damaged data file is moved aside before it is read
    for (const line of describeHealth(health)) { slog('repaired: ' + line); }
    slog('loading settings');
    migrateOldData();
    loadSettings();
    readJustUpdated();
    applyInstallerOptions();
    // A download folder that cannot be created (a disconnected drive, a removed folder, no permission) must never stop the app from starting:
    // use the system Downloads folder for this run and leave the saved choice alone, so it works again when the drive is back.
    slog(`settings loaded; download folder ${settings.downloadDir}`);
    // Asynchronous with a time limit: a folder on a dead network share or a missing drive can make the system wait for a very long time,
    // and the whole app would freeze at start-up if that wait happened on the main thread.
    const folderOk = await Health.folderReachable(settings.downloadDir, 4000);
    if (!folderOk) {
      slog(`download folder unusable (${settings.downloadDir}); using the Downloads folder for now`);
      tempDir = { real: settings.downloadDir, temp: app.getPath('downloads') };
      settings = { ...settings, downloadDir: tempDir.temp };
    }
    slog('starting the engine');
    manager = new EngineClient({
      dataDir: app.getPath('userData'), downloadDir: settings.downloadDir, maxConcurrent: settings.maxConcurrent,
      connections: settings.connections, speedLimit: settings.speedLimitKB * 1024, binDir: toolsDir(), media: mediaConfig(),
    });
    // The engine process loads the saved downloads. Never wait for it forever: the window must open even if the engine is slow (its list arrives later).
    const engineUp = await Promise.race([manager.ready.then(() => true), new Promise((r) => setTimeout(() => r(false), 20000))]);
    slog(engineUp ? 'engine ready' : 'engine NOT ready after 20 s (continuing; watchdog restarts it)');
    try { fs.rmSync(path.join(require('os').tmpdir(), 'Vexlo-preview'), { recursive: true, force: true }); } catch { /* copies from the last run, may be in use */ }
    stats = new Stats(path.join(app.getPath('userData'), 'stats.json'));
    wireManager();
    registerIpc();
    registerNativeHost();
    applySettings(null);
    createTray();
    createMainWindow({ hidden: (process.argv.includes('--hidden') || startedHiddenByHelper()) && !!tray });
    app.on('activate', showMain);
    setInterval(runSchedule, 20000);
    try { powerMonitor.on('resume', retryAfterWake); } catch { /* not available */ }
    startAutoUpdate();
    slog('started');
    startedOk = true;
    clearTimeout(startWatch);
    Health.markStarted(dataDir);
    if (recWin) { recWin.close(); if (!(process.argv.includes('--hidden') && tray)) { showMain(); } } // it did start after all
    if (safeMode && Notification.isSupported()) { new Notification({ title: 'Vexlo', body: T('Lần mở trước bị gián đoạn. Vexlo đã tự kiểm tra dữ liệu và khởi động lại bình thường.') }).show(); }
  }).catch((e) => {
    slog(`startup failed: ${e && e.stack || e}`);
    openRecovery();
    try { require('electron').dialog.showErrorBox('Vexlo', `Vexlo could not start.\n\n${e && e.message || e}\n\nDetails: ${path.join(app.getPath('userData'), 'startup.log')}`); } catch { /* nothing more to do */ }
  });

  app.on('before-quit', (e) => {
    slog('quit requested');
    if (quitting && !manager) { return; }
    quitting = true;
    if (manager) {
      e.preventDefault();
      const m = manager;
      manager = null;
      // Never let a stuck shutdown keep the process (and its single-instance lock) alive: the browser extension could not start a new copy.
      setTimeout(() => app.exit(0), 6000).unref();
      Promise.resolve()
        .then(() => m.shutdown())
        .then(() => (api ? api.close() : null))
        .catch(() => {})
        .finally(() => app.exit(0));
    }
  });
  // With "close to tray" the app stays alive without windows; otherwise closing the last window quits.
  app.on('window-all-closed', () => { if (process.platform !== 'darwin' && (!tray || !settings.closeToTray)) { app.quit(); } });
}

main();
