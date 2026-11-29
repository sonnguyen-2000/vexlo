//! Previews of unfinished downloads and the import list reader (no network needed).
use std::path::PathBuf;
use vexlo_core::segments::Segment;
use vexlo_net::download::DownloadState;
use vexlo_net::import::parse_import_list;
use vexlo_net::preview::{
    contiguous_bytes, copy_prefix, preview_file, preview_media, preview_seg, Preview,
};
use vexlo_net::segmented::{Kind, SegState};
use vexlo_net::ytdlp::MediaState;

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("vexlo-preview-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn bytes(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i % 251) as u8).collect()
}

#[test]
fn copy_prefix_stops_at_the_limit_or_the_end() {
    let d = temp_dir("copy");
    std::fs::write(d.join("a"), bytes(3_000_000)).unwrap();
    assert_eq!(
        copy_prefix(&d.join("a"), &d.join("b"), 1_500_000).unwrap(),
        1_500_000
    );
    assert_eq!(std::fs::read(d.join("b")).unwrap(), bytes(1_500_000));
    assert_eq!(
        copy_prefix(&d.join("a"), &d.join("c"), 9_000_000).unwrap(),
        3_000_000
    );
    assert!(copy_prefix(&d.join("missing"), &d.join("x"), 5).is_err());
}

fn seg(start: i64, end: i64, pos: i64) -> Segment {
    Segment {
        start,
        end,
        pos,
        done: pos > end,
        running: false,
    }
}

#[test]
fn contiguous_bytes_counts_only_what_has_no_gap() {
    let mut st = DownloadState::new("http://x/a.bin", &PathBuf::from("."), 4);
    st.downloaded = 777;
    assert_eq!(contiguous_bytes(&st), 777); // one stream
    st.segments = vec![seg(0, 99, 100), seg(100, 199, 150), seg(200, 299, 250)];
    assert_eq!(contiguous_bytes(&st), 150); // second segment is not finished: stop there
    st.segments = vec![seg(0, 99, 100), seg(100, 199, 200), seg(200, 299, 210)];
    assert_eq!(contiguous_bytes(&st), 210);
    st.segments = vec![seg(0, 99, 50), seg(100, 199, 200)];
    assert_eq!(contiguous_bytes(&st), 50);
    st.segments = vec![seg(10, 99, 50)];
    assert_eq!(contiguous_bytes(&st), 0); // does not start at zero
}

#[test]
fn a_file_preview_copies_the_part_prefix() {
    let (dir, out) = (temp_dir("file"), temp_dir("fileout"));
    let mut st = DownloadState::new("http://x/movie.mp4", &dir, 1);
    assert_eq!(preview_file(&st, &out), Preview::No("none"));
    st.path = dir.join("movie.mp4");
    st.filename = "movie.mp4".into();
    assert_eq!(preview_file(&st, &out), Preview::No("none")); // no part file yet
    std::fs::write(st.part_path(), bytes(2 * 1024 * 1024)).unwrap();
    st.downloaded = 100 * 1024;
    assert_eq!(preview_file(&st, &out), Preview::No("small"));
    st.downloaded = 1024 * 1024;
    match preview_file(&st, &out) {
        Preview::Ready { path, bytes: n } => {
            assert_eq!(n, 1024 * 1024);
            assert_eq!(path, out.join("movie.mp4"));
            assert_eq!(std::fs::read(path).unwrap(), bytes(1024 * 1024));
        }
        other => panic!("{:?}", other),
    }
}

#[test]
fn a_segment_preview_joins_the_pieces_in_order() {
    let (dir, out) = (temp_dir("seg"), temp_dir("segout"));
    let mut st = SegState::new("http://x/a.m3u8", &dir, Kind::Hls, "best", 4);
    st.path = dir.join("clip.mp4");
    st.filename = "clip.mp4".into();
    let parts = st.parts_dir();
    assert_eq!(preview_seg(&st, &out), Preview::No("small"));
    std::fs::create_dir_all(&parts).unwrap();
    std::fs::write(parts.join("t0-000000.seg"), b"INIT").unwrap();
    assert_eq!(preview_seg(&st, &out), Preview::No("small")); // only the init piece
    std::fs::write(parts.join("t0-000001.seg"), b"one").unwrap();
    std::fs::write(parts.join("t0-000002.seg"), b"two").unwrap();
    std::fs::write(parts.join("t0-000004.seg"), b"gap").unwrap(); // after a gap: ignored
    match preview_seg(&st, &out) {
        Preview::Ready { path, bytes: n } => {
            assert_eq!(path, out.join("clip.mp4"));
            assert_eq!(n, 10);
            assert_eq!(std::fs::read(path).unwrap(), b"INITonetwo");
        }
        other => panic!("{:?}", other),
    }
    // a transport stream starts with 0x47
    std::fs::remove_file(parts.join("t0-000000.seg")).unwrap();
    std::fs::write(parts.join("t0-000001.seg"), [0x47u8, 1, 2]).unwrap();
    match preview_seg(&st, &out) {
        Preview::Ready { path, .. } => assert_eq!(path, out.join("clip.ts")),
        other => panic!("{:?}", other),
    }
}

#[test]
fn a_media_preview_takes_the_biggest_piece() {
    let (dir, out) = (temp_dir("media"), temp_dir("mediaout"));
    let mut st = MediaState::new("https://youtu.be/x", &dir, "best");
    assert_eq!(preview_media(&st, &out), Preview::No("none"));
    st.base = "Video".into();
    assert_eq!(preview_media(&st, &out), Preview::No("small"));
    std::fs::write(dir.join("Video.f137.mp4.part"), bytes(600 * 1024)).unwrap();
    std::fs::write(dir.join("Video.f140.m4a.part"), bytes(300 * 1024)).unwrap();
    std::fs::write(dir.join("Video.f137.mp4.ytdl"), bytes(900 * 1024)).unwrap(); // bookkeeping: skipped
    std::fs::write(dir.join("Other.mp4"), bytes(900 * 1024)).unwrap(); // another download
    match preview_media(&st, &out) {
        Preview::Ready { path, bytes: n } => {
            assert_eq!(path, out.join("Video.f137.mp4"));
            assert_eq!(n, 600 * 1024);
        }
        other => panic!("{:?}", other),
    }
}

#[test]
fn import_lists_read_text_and_exports() {
    let text = "\u{feff}https://a.com/x.zip\r\n  https://a.com/y.zip  \nnot a link\nftp://z/1\nhttps://a.com/x.zip\n\nhttps://\n";
    let l = parse_import_list(text);
    assert_eq!(
        l.iter().map(|i| i.url.as_str()).collect::<Vec<_>>(),
        ["https://a.com/x.zip", "https://a.com/y.zip"]
    );
    let json = r#"{"app":"vexlo","items":[{"url":"https://h/a","filename":"a:b.mp4","kind":"hls","page":"https://p/"},"https://h/b",{"url":"https://h/c","kind":"zip","page":"ftp://p"},{"nourl":1},{"url":"https://h/a"}]}"#;
    let l = parse_import_list(json);
    assert_eq!(l.len(), 3);
    assert_eq!(
        (
            l[0].filename.as_str(),
            l[0].kind.as_str(),
            l[0].page.as_str()
        ),
        ("a_b.mp4", "hls", "https://p/")
    );
    assert_eq!((l[1].url.as_str(), l[1].kind.as_str()), ("https://h/b", ""));
    assert_eq!((l[2].kind.as_str(), l[2].page.as_str()), ("", ""));
    assert_eq!(
        parse_import_list(r#"["https://q/1","https://q/2"]"#).len(),
        2
    );
    assert!(parse_import_list(r#"{"items":5}"#).is_empty());
}
