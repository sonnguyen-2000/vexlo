//! Extraction with the system `tar` (what is left when neither WinRAR nor 7-Zip is installed).
use vexlo_net::extract::{self, Cancel, Outcome};

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("vexlo-extract-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn make_tar(dir: &std::path::Path) -> String {
    let src = dir.join("src");
    std::fs::create_dir_all(src.join("sub")).unwrap();
    std::fs::write(src.join("a.txt"), b"hello").unwrap();
    std::fs::write(src.join("sub").join("b.txt"), b"world!!").unwrap();
    let file = dir.join("pack.tar.gz");
    let ok = std::process::Command::new("tar").arg("czf").arg(&file).arg("-C").arg(&src).arg(".").status().unwrap().success();
    assert!(ok);
    file.to_string_lossy().to_string()
}

#[tokio::test]
async fn extracts_a_tar_and_reports_its_size() {
    let d = tmp("ok");
    let file = make_tar(&d);
    let dest = d.join("out").to_string_lossy().to_string();
    let cancel = Cancel::new();
    match extract::extract(&file, &dest, "", "", &cancel, &|_| {}).await {
        Outcome::Ok { dir, with } => {
            assert_eq!(dir, dest);
            assert_eq!(with, "tar");
        }
        _ => panic!("tar should unpack this"),
    }
    assert_eq!(std::fs::read(d.join("out").join("sub").join("b.txt")).unwrap(), b"world!!");
    assert_eq!(extract::dir_size(&d.join("out")).await, 12);
    let list = extract::list_entries(&file, "", "").await;
    assert_eq!(list["ok"], true);
    // how folders are written in the listing differs between GNU tar and the Windows one: only check that files are seen
    assert!(list["count"].as_u64().unwrap() >= 1);
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_broken_archive_fails_and_leaves_no_new_folder() {
    let d = tmp("bad");
    let file = d.join("broken.tar.gz");
    std::fs::write(&file, b"this is not an archive").unwrap();
    let dest = d.join("out");
    let cancel = Cancel::new();
    match extract::extract(&file.to_string_lossy(), &dest.to_string_lossy(), "", "", &cancel, &|_| {}).await {
        Outcome::Failed { attempts, .. } => assert!(!attempts.is_empty()),
        _ => panic!("garbage must not unpack"),
    }
    assert!(!dest.exists());
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_cancelled_extraction_stops_before_it_starts() {
    let d = tmp("cancel");
    let file = make_tar(&d);
    let dest = d.join("out");
    let cancel = Cancel::new();
    cancel.cancel();
    assert!(matches!(extract::extract(&file, &dest.to_string_lossy(), "", "", &cancel, &|_| {}).await, Outcome::Canceled));
    assert!(!dest.exists());
    let _ = std::fs::remove_dir_all(&d);
}
