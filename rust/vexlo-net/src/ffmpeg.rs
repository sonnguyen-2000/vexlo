//! ffmpeg joins the picture and the sound of a video (yt-dlp, HLS, DASH). The Electron app carried its own copy; here it is
//! fetched once into the app's `bin` folder, from the yt-dlp project's ffmpeg builds, unless one is already on the PATH.
use std::path::{Path, PathBuf};
use std::time::Duration;

const DEFAULT_URL: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-win64-gpl.zip";

pub fn binary_path(bin_dir: &Path) -> PathBuf {
    bin_dir.join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" })
}

/// True when `ffmpeg` can be started from the PATH.
pub async fn on_path() -> bool {
    tokio::process::Command::new("ffmpeg")
        .arg("-version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
}

/// The path to use, or `None` when the system's own `ffmpeg` is fine. Downloads it (Windows) when there is none.
pub async fn ensure_ffmpeg(client: &reqwest::Client, bin_dir: &Path) -> Result<Option<PathBuf>, String> {
    let f = binary_path(bin_dir);
    if f.exists() {
        return Ok(Some(f));
    }
    if on_path().await {
        return Ok(None);
    }
    if !cfg!(windows) && std::env::var_os("VEXLO_FFMPEG_URL").is_none() {
        return Err("ffmpeg is not installed".into());
    }
    std::fs::create_dir_all(bin_dir).map_err(|e| e.to_string())?;
    let url = std::env::var("VEXLO_FFMPEG_URL").unwrap_or_else(|_| DEFAULT_URL.to_string());
    let zip_path = bin_dir.join("ffmpeg.download.zip");
    let mut res = client.get(url).timeout(Duration::from_secs(1800)).send().await.map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(format!("HTTP {}", res.status().as_u16()));
    }
    let total = res.content_length().unwrap_or(0);
    let mut got: u64 = 0;
    {
        use tokio::io::AsyncWriteExt;
        let mut out = tokio::fs::File::create(&zip_path).await.map_err(|e| e.to_string())?;
        while let Some(chunk) = res.chunk().await.map_err(|e| e.to_string())? {
            out.write_all(&chunk).await.map_err(|e| e.to_string())?;
            got += chunk.len() as u64;
        }
        out.flush().await.map_err(|e| e.to_string())?;
    }
    if total > 0 && got < total {
        let _ = std::fs::remove_file(&zip_path);
        return Err("download incomplete".into());
    }
    let (zp, target) = (zip_path.clone(), f.clone());
    let done = tokio::task::spawn_blocking(move || unpack_ffmpeg(&zp, &target)).await.map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&zip_path);
    done?;
    Ok(Some(f))
}

/// Take `bin/ffmpeg(.exe)` out of the archive.
fn unpack_ffmpeg(zip_path: &Path, target: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let want = if cfg!(windows) { "/bin/ffmpeg.exe" } else { "/bin/ffmpeg" };
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_file() && entry.name().ends_with(want) {
            let tmp = target.with_extension("part");
            {
                let mut out = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755));
            }
            std::fs::rename(&tmp, target).map_err(|e| e.to_string())?;
            return Ok(());
        }
    }
    Err("ffmpeg was not found in the archive".into())
}
