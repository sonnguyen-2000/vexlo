//! "Xem thử": a playable copy of what an unfinished download has so far (port of `previewFile` of the three JavaScript engines).
use crate::download::DownloadState;
use crate::segmented::SegState;
use crate::ytdlp::MediaState;
use serde_json::{json, Value};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Smallest prefix worth opening in a player.
pub const MIN_PREVIEW: u64 = 256 * 1024;
const MAX_PREVIEW: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preview {
    Ready {
        path: PathBuf,
        bytes: u64,
    },
    /// `none` (nothing on disk yet), `small` (not enough for a player) or `error`
    No(&'static str),
}

impl Preview {
    pub fn to_json(&self) -> Value {
        match self {
            Preview::Ready { path, bytes } => {
                json!({ "ok": true, "path": path.to_string_lossy(), "bytes": bytes })
            }
            Preview::No(reason) => json!({ "ok": false, "reason": reason }),
        }
    }
}

/// Copy the first `max` bytes of `from` into `to` (fewer when the file is shorter). Returns how many were copied.
pub fn copy_prefix(from: &Path, to: &Path, max: u64) -> std::io::Result<u64> {
    let mut src = std::fs::File::open(from)?;
    let mut out = std::fs::File::create(to)?;
    src.seek(SeekFrom::Start(0))?;
    let mut buf = vec![0u8; 1024 * 1024];
    let mut pos: u64 = 0;
    while pos < max {
        let want = (buf.len() as u64).min(max - pos) as usize;
        let n = src.read(&mut buf[..want])?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
        pos += n as u64;
    }
    out.flush()?;
    Ok(pos)
}

/// Bytes at the start of the file that are already in place (a player can use exactly these).
pub fn contiguous_bytes(st: &DownloadState) -> u64 {
    if st.segments.is_empty() {
        return st.downloaded.max(0) as u64; // one stream, written in order
    }
    let mut n: i64 = 0;
    for seg in &st.segments {
        if seg.start != n {
            break;
        }
        let got = seg.pos.min(seg.end + 1) - seg.start;
        n += got;
        if got < seg.end + 1 - seg.start {
            break;
        }
    }
    n.max(0) as u64
}

/// A plain file: the first bytes of the `.part` file that arrived without a gap.
pub fn preview_file(st: &DownloadState, out_dir: &Path) -> Preview {
    let part = st.part_path();
    if st.path.as_os_str().is_empty() || !part.exists() {
        return Preview::No("none");
    }
    let have = contiguous_bytes(st).min(MAX_PREVIEW);
    if have < MIN_PREVIEW {
        return Preview::No("small");
    }
    let name = if st.filename.is_empty() {
        st.path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    } else {
        st.filename.clone()
    };
    let to = out_dir.join(name);
    match copy_prefix(&part, &to, have) {
        Ok(bytes) => Preview::Ready { path: to, bytes },
        Err(_) => Preview::No("error"),
    }
}

fn seg_file(dir: &Path, idx: i64) -> PathBuf {
    dir.join(format!("t0-{:06}.seg", idx + 1)) // idx -1 is the init segment
}

/// HLS / DASH: the first pieces that are in place, joined into one file (video track only).
pub fn preview_seg(st: &SegState, out_dir: &Path) -> Preview {
    let dir = st.parts_dir();
    let mut parts: Vec<PathBuf> = vec![];
    let has_init = seg_file(&dir, -1).exists();
    if has_init {
        parts.push(seg_file(&dir, -1));
    }
    let mut i = 0;
    while seg_file(&dir, i).exists() {
        parts.push(seg_file(&dir, i));
        i += 1;
    }
    if parts.len() < if has_init { 2 } else { 1 } {
        return Preview::No("small");
    }
    let mut ext = "mp4";
    match std::fs::File::open(&parts[0]) {
        Ok(mut f) => {
            let mut b = [0u8; 1];
            if f.read(&mut b).unwrap_or(0) == 1 && b[0] == 0x47 {
                ext = "ts";
            }
        }
        Err(_) => return Preview::No("none"),
    }
    let name = if st.filename.is_empty() {
        "video".to_string()
    } else {
        st.filename.clone()
    };
    let base = match name.rfind('.') {
        Some(p) if p > 0 || name.len() > 1 => name[..p].to_string(),
        _ => name.clone(),
    };
    let base = if base.is_empty() { name } else { base };
    let to = out_dir.join(format!("{}.{}", base, ext));
    let res = (|| -> std::io::Result<u64> {
        let mut out = std::fs::File::create(&to)?;
        let mut total = 0u64;
        for f in &parts {
            let mut src = std::fs::File::open(f)?;
            total += std::io::copy(&mut src, &mut out)?;
        }
        out.flush()?;
        Ok(total)
    })();
    match res {
        Ok(bytes) => Preview::Ready { path: to, bytes },
        Err(_) => Preview::No("none"),
    }
}

/// yt-dlp: a copy of the biggest piece it has so far (fragmented files play up to where they stop).
pub fn preview_media(st: &MediaState, out_dir: &Path) -> Preview {
    if st.base.is_empty() {
        return Preview::No("none");
    }
    let prefix = format!("{}.", st.base).to_lowercase();
    let mut best: Option<(String, u64)> = None;
    let entries = match std::fs::read_dir(&st.dir) {
        Ok(e) => e,
        Err(_) => return Preview::No("none"),
    };
    for e in entries.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        let l = n.to_lowercase();
        if !l.starts_with(&prefix)
            || l.ends_with(".ytdl")
            || l.ends_with(".temp")
            || l.ends_with(".tmp")
        {
            continue;
        }
        if let Ok(md) = e.metadata() {
            if md.is_file() && best.as_ref().map(|b| md.len() > b.1).unwrap_or(true) {
                best = Some((n, md.len()));
            }
        }
    }
    let (name, size) = match best {
        Some(b) if b.1 >= MIN_PREVIEW => b,
        _ => return Preview::No("small"),
    };
    let shown = if name.to_lowercase().ends_with(".part") {
        name[..name.len() - 5].to_string()
    } else {
        name.clone()
    };
    let to = out_dir.join(shown);
    match copy_prefix(&st.dir.join(&name), &to, size.min(MAX_PREVIEW)) {
        Ok(bytes) => Preview::Ready { path: to, bytes },
        Err(_) => Preview::No("none"),
    }
}

/// The folder previews are written to; copies older than 6 hours are removed first.
pub fn preview_dir() -> PathBuf {
    let dir = std::env::temp_dir().join("Vexlo-preview");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(rd) = std::fs::read_dir(&dir) {
        let limit = std::time::Duration::from_secs(6 * 3600);
        for e in rd.flatten() {
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .map(|a| a > limit)
                .unwrap_or(false);
            if old {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    dir
}
