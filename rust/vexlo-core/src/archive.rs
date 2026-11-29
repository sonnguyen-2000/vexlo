//! Archives (port of the archive helpers of `src/core/util.js`): which files are archives, which program can unpack or list
//! them, and how to read the lists those programs print. Nothing here starts a program or touches the disk (except
//! `extract_dir_for`, which only looks for a free folder name).
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const ARCHIVE_EXT: [&str; 13] = ["zip", "7z", "rar", "tar", "tgz", "tbz2", "txz", "tar.gz", "tar.bz2", "tar.xz", "gz", "bz2", "xz"];

/// `name.zip`, `name.tar.gz`, ... (any letter case)
pub fn is_archive(name: &str) -> bool {
    archive_ext_start(name).is_some()
}

/// Byte index of the leftmost `.` from which the rest of the name is an archive extension.
fn archive_ext_start(name: &str) -> Option<usize> {
    for (i, c) in name.char_indices() {
        if c == '.' && ARCHIVE_EXT.contains(&name[i + 1..].to_lowercase().as_str()) {
            return Some(i);
        }
    }
    None
}

/// File name without folder (both `\` and `/` separate folders, like Windows) and without the archive extension.
pub fn archive_stem(file: &str) -> String {
    let base = file.rsplit(|c| c == '\\' || c == '/').next().unwrap_or("");
    let stem = match archive_ext_start(base) {
        Some(i) => &base[..i],
        None => base,
    };
    if stem.is_empty() { "extracted".into() } else { stem.into() }
}

/// Folder to unpack `file` into, inside `base_dir`: `Name`, or `Name (1)`... when that exists.
pub fn extract_dir_in(file: &str, base_dir: &Path) -> PathBuf {
    let name = crate::util::sanitize_filename(&archive_stem(file), "download");
    crate::util::unique_path(base_dir, if name.is_empty() { "extracted" } else { &name }, &Default::default())
}

/// Folder next to the archive.
pub fn extract_dir_for(file: &str) -> PathBuf {
    let dir = Path::new(file).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    extract_dir_in(file, &dir)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cmd {
    pub name: String,
    pub exe: String,
    pub args: Vec<String>,
}

/// What the machine looks like to the finder of unpacking programs.
pub struct Machine<'a> {
    pub windows: bool,
    /// `ProgramFiles`, `ProgramFiles(x86)`, `ProgramW6432`, `SystemRoot`
    pub env: &'a HashMap<String, String>,
    pub exists: &'a dyn Fn(&str) -> bool,
    /// folder the user picked for portable installs ("" = none)
    pub tool_dir: &'a str,
}

fn win_join(a: &str, b: &str) -> String {
    let joined = format!("{}\\{}", a, b).replace('/', "\\");
    let (lead, rest) = if joined.starts_with("\\\\") { ("\\\\", &joined[2..]) } else { ("", joined.as_str()) };
    let mut out = String::from(lead);
    let mut prev_sep = false;
    for c in rest.chars() {
        if c == '\\' {
            if !prev_sep { out.push(c); }
            prev_sep = true;
        } else {
            out.push(c);
            prev_sep = false;
        }
    }
    out
}

fn win_basename(p: &str) -> &str {
    p.rsplit(|c| c == '\\' || c == '/').next().unwrap_or("")
}

fn env_get<'a>(m: &'a Machine, k: &str) -> Option<&'a str> {
    m.env.get(k).map(|s| s.as_str()).filter(|s| !s.is_empty())
}

fn find_tool(m: &Machine, rel: &str) -> String {
    if !m.tool_dir.is_empty() {
        let c = win_join(m.tool_dir, win_basename(rel));
        if (m.exists)(&c) { return c; }
    }
    let mut roots: Vec<String> = vec![];
    for r in [env_get(m, "ProgramFiles"), env_get(m, "ProgramFiles(x86)"), env_get(m, "ProgramW6432"), Some("C:\\Program Files"), Some("C:\\Program Files (x86)")].into_iter().flatten() {
        if !roots.iter().any(|x| x == r) { roots.push(r.to_string()); }
    }
    for r in roots {
        let f = win_join(&r, rel);
        if (m.exists)(&f) { return f; }
    }
    String::new()
}

fn ext_of(file: &str) -> String {
    match file.rfind('.') {
        Some(i) if i + 1 < file.len() && file[i + 1..].chars().all(|c| c.is_ascii_alphanumeric()) => file[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

fn tar_exe(m: &Machine) -> String {
    if m.windows { win_join(env_get(m, "SystemRoot").unwrap_or("C:\\Windows"), "System32\\tar.exe") } else { "tar".into() }
}

fn cmd(name: &str, exe: &str, args: Vec<String>) -> Cmd {
    Cmd { name: name.into(), exe: exe.into(), args }
}

fn pw_arg(pw: &str) -> String {
    if pw.is_empty() { "-p-".into() } else { format!("-p{}", pw) }
}

/// Programs that can unpack `file` into `dest`, best choice first. On Windows: WinRAR (UnRAR.exe / WinRAR.exe) and 7-Zip in
/// their usual folders, and always tar (built into Windows 10+) as the last resort.
pub fn extract_commands(file: &str, dest: &str, m: &Machine, password: &str) -> Vec<Cmd> {
    let ext = ext_of(file);
    let tar = cmd("tar", &tar_exe(m), vec!["-xf".into(), file.into(), "-C".into(), dest.into()]);
    if !m.windows { return if password.is_empty() { vec![tar] } else { vec![] }; }
    let with_slash = if dest.ends_with('\\') { dest.to_string() } else { format!("{}\\", dest) };
    let (unrar, winrar, seven) = (find_tool(m, "WinRAR\\UnRAR.exe"), find_tool(m, "WinRAR\\WinRAR.exe"), find_tool(m, "7-Zip\\7z.exe"));
    let cmd_unrar = if unrar.is_empty() { None } else { Some(cmd("unrar", &unrar, vec!["x".into(), "-y".into(), pw_arg(password), "-idq".into(), file.into(), with_slash.clone()])) };
    let cmd_winrar = if winrar.is_empty() { None } else { Some(cmd("winrar", &winrar, vec!["x".into(), "-ibck".into(), "-y".into(), pw_arg(password), file.into(), with_slash.clone()])) };
    let cmd_seven = if seven.is_empty() {
        None
    } else {
        let mut a = vec!["x".to_string(), "-y".to_string()];
        if !password.is_empty() { a.push(format!("-p{}", password)); }
        a.push(format!("-o{}", dest));
        a.push(file.into());
        Some(cmd("7zip", &seven, a))
    };
    let rar_any = cmd_unrar.clone().or(cmd_winrar.clone());
    let list: Vec<Option<Cmd>> = match ext.as_str() {
        "rar" => vec![cmd_unrar, cmd_winrar, cmd_seven, Some(tar)],
        "7z" => vec![cmd_seven, rar_any, Some(tar)],
        _ => vec![Some(tar), cmd_seven, rar_any],
    };
    list.into_iter().flatten().filter(|c| !(!password.is_empty() && c.name == "tar")).collect()
}

/// The command that lists an archive with the size of every file (UnRAR for rar, 7-Zip otherwise); `None` = no percentage possible.
pub fn list_command(file: &str, m: &Machine, password: &str) -> Option<Cmd> {
    if !m.windows { return None; }
    let ext = ext_of(file);
    let unrar = find_tool(m, "WinRAR\\UnRAR.exe");
    let seven = find_tool(m, "7-Zip\\7z.exe");
    if ext == "rar" && !unrar.is_empty() {
        return Some(cmd("unrar", &unrar, vec!["lt".into(), "-y".into(), pw_arg(password), file.into()]));
    }
    if !seven.is_empty() {
        let mut a = vec!["l".to_string(), "-slt".to_string(), "-y".to_string()];
        if !password.is_empty() { a.push(format!("-p{}", password)); }
        a.push(file.into());
        return Some(cmd("7zip", &seven, a));
    }
    None
}

/// The command that lists the files in an archive: UnRAR / 7-Zip when present, else tar (names only, no sizes).
pub fn entries_command(file: &str, m: &Machine, password: &str) -> Option<Cmd> {
    if let Some(c) = list_command(file, m, password) { return Some(c); }
    if !password.is_empty() { return None; } // tar cannot read encrypted archives
    Some(cmd("tar", &tar_exe(m), vec!["-tf".into(), file.into()]))
}

fn only_digits(s: &str) -> Option<u64> {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) { s.parse().ok() } else { None }
}

/// Total unpacked size in bytes from what the list program printed (0 when it cannot be read).
pub fn parse_listed_total(tool: &str, out: &str) -> u64 {
    let mut total: u64 = 0;
    if tool == "unrar" {
        for line in out.split('\n') {
            if let Some(r) = line.trim_start().strip_prefix("Size:") {
                if let Some(n) = only_digits(r.trim()) { total += n; }
            }
        }
    } else {
        // before the dashes line, "Size =" is the archive itself
        let i = match out.find("----------") { Some(i) => i, None => return 0 };
        for line in out[i..].split('\n') {
            if let Some(r) = line.strip_prefix("Size = ") {
                if let Some(n) = only_digits(r.trim_end()) { total += n; }
            }
        }
    }
    total
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub dir: bool,
    pub encrypted: bool,
}

/// Value of the first line `Key<sep>value` in a block (`:` allows spaces before the key and after the colon); `None` when absent or empty.
fn field(block: &str, key: &str, sep: &str) -> Option<String> {
    let prefix = format!("{}{}", key, sep);
    for line in block.split('\n') {
        let t = if sep == ":" { line.trim_start() } else { line };
        if let Some(r) = t.strip_prefix(prefix.as_str()) {
            let trimmed = if sep == ":" { r.trim_start() } else { r };
            if !trimmed.is_empty() { return Some(trimmed.to_string()); }
            if !r.is_empty() { return Some(" ".to_string()); } // only blanks: the regex gives one back to `.+`
        }
    }
    None
}

/// Split at blank lines (`\n` + optional spaces + `\n`).
fn blocks(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur: Vec<&str> = vec![];
    for line in text.split('\n') {
        if line.trim().is_empty() && !cur.is_empty() {
            out.push(cur.join("\n"));
            cur.clear();
        } else if !line.trim().is_empty() {
            cur.push(line);
        }
    }
    if !cur.is_empty() { out.push(cur.join("\n")); }
    out
}

/// The files inside an archive, from what the list program printed.
pub fn parse_listed_entries(tool: &str, out: &str) -> Vec<Entry> {
    let text = out.replace('\r', "");
    let mut res = vec![];
    if tool == "tar" {
        for line in text.split('\n') {
            let n = line.trim();
            if !n.is_empty() {
                res.push(Entry { name: n.strip_suffix('/').unwrap_or(n).to_string(), size: 0, dir: n.ends_with('/'), encrypted: false });
            }
        }
        return res;
    }
    if tool == "unrar" {
        for b in blocks(&text) {
            let name = match field(&b, "Name", ":") { Some(n) => n, None => continue };
            let ty = field(&b, "Type", ":");
            let size = field(&b, "Size", ":").and_then(|s| leading_digits(&s));
            let flags = field(&b, "Flags", ":");
            res.push(Entry {
                name: name.trim().to_string(),
                size: size.unwrap_or(0),
                dir: ty.map(|t| first_word(&t).to_lowercase().contains("dir")).unwrap_or(false),
                encrypted: flags.map(|f| f.to_lowercase().contains("encrypted")).unwrap_or(false),
            });
        }
        return res;
    }
    let i = match text.find("----------") { Some(i) => i, None => return res };
    for b in blocks(&text[i + 10..]) {
        let name = match field(&b, "Path", " = ") { Some(n) => n, None => continue };
        let size = field(&b, "Size", " = ").and_then(|s| leading_digits(&s));
        let folder = field(&b, "Folder", " = ").and_then(|s| s.chars().next());
        let enc = field(&b, "Encrypted", " = ").and_then(|s| s.chars().next());
        res.push(Entry { name: name.trim().to_string(), size: size.unwrap_or(0), dir: folder == Some('+'), encrypted: enc == Some('+') });
    }
    res
}

fn leading_digits(s: &str) -> Option<u64> {
    let d: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    if d.is_empty() { None } else { d.parse().ok() }
}

fn first_word(s: &str) -> String {
    s.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Code {
    Num(i64),
    Other,
}

#[derive(Debug, Clone)]
pub struct Attempt {
    pub name: String,
    pub code: Code,
    pub msg: String,
}

/// A short reason for a failed extraction: `password`, `space`, `corrupt`, `format`, `missing` or `unknown`.
pub fn explain_extract_failure(attempts: &[Attempt]) -> &'static str {
    let all = attempts.iter().map(|a| a.msg.as_str()).collect::<Vec<_>>().join(" | ").to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| all.contains(w));
    let code_is = |n: i64| attempts.iter().filter(|a| a.name != "tar").any(|a| a.code == Code::Num(n));
    if has(&["password", "encrypt"]) || code_is(11) { return "password"; }
    if has(&["no space", "disk full", "not enough space"]) || code_is(5) { return "space"; }
    if has(&["crc", "checksum", "corrupt", "data error", "unexpected end", "damaged", "truncated", "headers error"]) || code_is(3) { return "corrupt"; }
    if has(&["unrecognized", "not an archive", "unsupported", "cannot open", "is not rar", "not supported", "unknown archive"]) { return "format"; }
    if has(&["no such file", "cannot find", "not found"]) { return "missing"; }
    "unknown"
}
