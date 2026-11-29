//! `vexlo-host <settings.json> [<Vexlo.exe>]`: Firefox / Chrome start this through the native-messaging manifest.
//! It answers over stdin/stdout (4-byte length + JSON); the work is in `vexlo_net::native_host`.
use std::path::PathBuf;
use vexlo_net::native_host::{run_stdio, HostConfig};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut args = std::env::args().skip(1);
    let settings_path = match args.next() {
        Some(p) => PathBuf::from(p),
        None => return,
    };
    let app_exe = args.next().filter(|p| !p.is_empty()).map(PathBuf::from);
    let cfg = HostConfig { settings_path, app_exe };
    if let Err(e) = run_stdio(&cfg).await {
        cfg.log(&format!("error: {}", e));
    }
}
