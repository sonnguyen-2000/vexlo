//! Finding downloads in a web page (port of `src/core/grab.js`). The JavaScript uses regular expressions; they are
//! written out by hand here, with the same "first match, greedy / lazy" behaviour.
use crate::util::is_js_space;
use crate::{category, urljoin, util};

const IMAGE_EXT: [&str; 12] = ["jpg", "jpeg", "png", "gif", "webp", "bmp", "svg", "ico", "avif", "tif", "tiff", "heic"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub url: String,
    pub name: String,
    pub text: String,
    pub kind: String,
    pub tag: String,
    pub page: bool,
}

fn is_hex(c: u8) -> bool { c.is_ascii_hexdigit() }

/// `&amp; &lt; &gt; &quot; &apos; &#65; &#x41;` (any letter case) turned into characters; anything else is left as it is.
pub fn decode_entities(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if b[i] == b'&' {
            if let Some((rep, len)) = entity_at(s, i) {
                out.push_str(&rep);
                i += len;
                continue;
            }
        }
        let c = s[i..].chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

fn entity_at(s: &str, i: usize) -> Option<(String, usize)> {
    let rest = &s.as_bytes()[i + 1..];
    for (name, rep) in [("amp", "&"), ("lt", "<"), ("gt", ">"), ("quot", "\""), ("apos", "'")] {
        let n = name.len();
        if rest.len() > n && rest[..n].eq_ignore_ascii_case(name.as_bytes()) && rest[n] == b';' {
            return Some((rep.to_string(), n + 2));
        }
    }
    if rest.first() != Some(&b'#') { return None; }
    let after = &rest[1..];
    let hex = matches!(after.first(), Some(b'x') | Some(b'X'));
    let digits = if hex { &after[1..] } else { after };
    let run = digits.iter().take_while(|c| is_hex(**c)).count();
    if run == 0 || digits.get(run) != Some(&b';') { return None; }
    let n: Option<u64> = if hex {
        digits[..run].iter().try_fold(0u64, |a, c| a.checked_mul(16)?.checked_add((*c as char).to_digit(16)? as u64))
    } else {
        let dec = digits[..run].iter().take_while(|c| c.is_ascii_digit()).count();
        if dec == 0 { return None; } // parseInt gives NaN
        digits[..dec].iter().try_fold(0u64, |a, c| a.checked_mul(10)?.checked_add((*c - b'0') as u64))
    };
    let n = n?;
    if n == 0 || n >= 0x11_0000 { return None; }
    let ch = char::from_u32(n as u32).unwrap_or('\u{fffd}'); // a lone surrogate cannot be a Rust char
    let prefix = 1 + 1 + if hex { 1 } else { 0 } + run + 1; // & # [x] digits ;
    Some((ch.to_string(), prefix))
}

/// "image", or the category id of the address ("video", "music", "archive", "program", "document", "other").
pub fn link_type(url: &str) -> String {
    let before_query = url.split('?').next().unwrap_or("");
    let text = format!("{}?", before_query);
    let b = text.as_bytes();
    let mut ext = String::new();
    for i in 0..b.len() {
        if b[i] != b'.' { continue; }
        let run = b[i + 1..].iter().take_while(|c| c.is_ascii_alphanumeric()).count();
        if (1..=6).contains(&run) && matches!(b.get(i + 1 + run), Some(b'?') | Some(b'#') | None) {
            ext = text[i + 1..i + 1 + run].to_ascii_lowercase();
            break;
        }
    }
    if IMAGE_EXT.contains(&ext.as_str()) { return "image".into(); }
    category::category_of(url, "file").id().to_string()
}

pub fn utf16_prefix(s: &str, n: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        let w = c.len_utf16();
        if used + w > n {
            if w == 2 && used < n { out.push('\u{fffd}'); } // cut inside a surrogate pair
            break;
        }
        out.push(c);
        used += w;
    }
    out
}

fn collapse_spaces(s: &str) -> String {
    let mut out = String::new();
    let mut in_space = false;
    for c in s.chars() {
        if is_js_space(c) {
            if !in_space { out.push(' '); }
            in_space = true;
        } else {
            out.push(c);
            in_space = false;
        }
    }
    out.trim_matches(is_js_space).to_string()
}

/// `text.replace(/<[^>]*>/g, ' ')`
fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < s.len() {
        if s.as_bytes()[i] == b'<' {
            if let Some(j) = s[i + 1..].find('>') {
                out.push(' ');
                i += 1 + j + 1;
                continue;
            }
        }
        let c = s[i..].chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

fn skip_spaces(s: &str, mut i: usize) -> usize {
    while let Some(c) = s[i..].chars().next() {
        if !is_js_space(c) { break; }
        i += c.len_utf8();
    }
    i
}

/// At `i` (just after the name): `\s*=\s*` then a quoted or bare value. Returns (value, end).
fn value_after_name(s: &str, i: usize) -> Option<(String, usize)> {
    let mut j = skip_spaces(s, i);
    if s.as_bytes().get(j) != Some(&b'=') { return None; }
    j = skip_spaces(s, j + 1);
    let rest = &s[j..];
    match rest.as_bytes().first() {
        Some(q @ (b'"' | b'\'')) => {
            if let Some(e) = rest[1..].find(*q as char) {
                return Some((rest[1..1 + e].to_string(), j + 1 + e + 1));
            }
        }
        _ => {}
    }
    // bare value: [^\s>]+ (also reached when a quote never closes)
    let mut e = 0;
    for c in rest.chars() {
        if is_js_space(c) || c == '>' { break; }
        e += c.len_utf8();
    }
    if e == 0 { None } else { Some((rest[..e].to_string(), j + e)) }
}

/// Value of the first ` name=value` in a tag ("" when there is none).
fn attr(tag: &str, name: &str) -> String {
    let n = name.len();
    for (i, c) in tag.char_indices() {
        if !is_js_space(c) { continue; }
        let st = i + c.len_utf8();
        if tag.as_bytes().len() >= st + n && tag.as_bytes()[st..st + n].eq_ignore_ascii_case(name.as_bytes()) && tag.is_char_boundary(st + n) {
            if let Some((v, _)) = value_after_name(tag, st + n) { return v; }
        }
    }
    String::new()
}

/// Every `<tag\s[^>]*>` for one of `names` (the whole tag text, up to the first `>`), in order.
fn find_tags(src: &str, low: &str, names: &[&str]) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut i = 0;
    while let Some(p) = low[i..].find('<') {
        let at = i + p;
        let mut hit = None;
        for n in names {
            let e = at + 1 + n.len();
            if low[at + 1..].starts_with(n) {
                if let Some(c) = src[e..].chars().next() {
                    if is_js_space(c) { hit = Some((n, e + c.len_utf8())); break; }
                }
            }
        }
        if let Some((n, body)) = hit {
            if let Some(gt) = src[body..].find('>') {
                out.push((n.to_string(), src[at..body + gt + 1].to_string()));
                i = body + gt + 1;
                continue;
            }
        }
        i = at + 1;
    }
    out
}

/// `<a ...>text</a>` pieces: (whole text, inner text).
fn find_anchors(src: &str, low: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut i = 0;
    while let Some(p) = low[i..].find('<') {
        let at = i + p;
        if low[at + 1..].starts_with('a') {
            let e = at + 2;
            if let Some(c) = src[e..].chars().next() {
                if is_js_space(c) {
                    let body = e + c.len_utf8();
                    if let Some(gt) = src[body..].find('>') {
                        let inner_start = body + gt + 1;
                        if let Some(end) = low[inner_start..].find("</a>") {
                            out.push((src[at..inner_start + end + 4].to_string(), src[inner_start..inner_start + end].to_string()));
                            i = inner_start + end + 4;
                            continue;
                        }
                    }
                }
            }
        }
        i = at + 1;
    }
    out
}

/// href of the first `<base ... href="...">` tag: the match is the last `href=` inside the tag that has a closing quote.
fn base_href(src: &str, low: &str) -> Option<String> {
    let mut i = 0;
    while let Some(p) = low[i..].find("<base") {
        let at = i + p;
        let e = at + 5;
        if let Some(c) = src[e..].chars().next() {
            if is_js_space(c) {
                let body = e + c.len_utf8();
                let seg_end = src[body..].find('>').map(|g| body + g).unwrap_or(src.len());
                let mut cands: Vec<usize> = vec![];
                let mut k = body;
                while let Some(h) = low[k..seg_end].find("href") {
                    cands.push(k + h);
                    k = k + h + 1;
                    if k >= seg_end { break; }
                }
                for &h in cands.iter().rev() {
                    let j = skip_spaces(src, h + 4);
                    if src.as_bytes().get(j) != Some(&b'=') { continue; }
                    let j = skip_spaces(src, j + 1);
                    if let Some(q @ (b'"' | b'\'')) = src.as_bytes().get(j) {
                        if let Some(end) = src[j + 1..].find(*q as char) {
                            return Some(src[j + 1..j + 1 + end].to_string());
                        }
                    }
                }
            }
        }
        i = at + 1;
    }
    None
}

fn is_blocked_scheme(v: &str) -> bool {
    let l = v.to_ascii_lowercase();
    ["javascript:", "mailto:", "tel:", "data:", "blob:", "about:"].iter().any(|p| l.starts_with(p))
}

fn is_page(pathname: &str) -> bool {
    let (_, last) = match pathname.rfind('.') { Some(i) => (&pathname[..i], &pathname[i + 1..]), None => ("", "") };
    let has_ext = !last.is_empty() && last.len() <= 6 && last.bytes().all(|c| c.is_ascii_alphanumeric()) && pathname.contains('.');
    let l = last.to_ascii_lowercase();
    !has_ext || (pathname.contains('.') && ["htm", "html", "php", "asp", "aspx", "jsp"].contains(&l.as_str()))
}

/// Every downloadable-looking address in an HTML page: links, images (also srcset), video / audio / source tags.
pub fn extract_page_links(html: &str, base_url: &str) -> Vec<Link> {
    let low = html.to_ascii_lowercase();
    let mut base = match urljoin::resolve("", base_url) { Ok(b) => b, Err(_) => return vec![] };
    if let Some(h) = base_href(html, &low) {
        if let Ok(b) = urljoin::resolve(&decode_entities(&h), &base) { base = b; }
    }
    let mut out: Vec<Link> = vec![];
    let mut add = |raw: &str, tag: &str, text: &str| {
        if raw.is_empty() { return; }
        let v = decode_entities(raw);
        let v = v.trim_matches(is_js_space);
        if v.is_empty() || is_blocked_scheme(v) || v.starts_with('#') { return; }
        let resolved = match urljoin::resolve(v, &base) { Ok(u) => u, Err(_) => return };
        let l = resolved.to_ascii_lowercase();
        if !(l.starts_with("http://") || l.starts_with("https://")) { return; }
        let url = match resolved.find('#') { Some(i) => resolved[..i].to_string(), None => resolved };
        if let Some(e) = out.iter_mut().find(|e| e.url == url) {
            if !text.is_empty() && e.text.is_empty() { e.text = text.to_string(); }
            return;
        }
        let kind = link_type(&url);
        let name = util::filename_from_url(&url);
        let pathname = urljoin::http_parts(&url).map(|p| p.2).unwrap_or_default();
        let page = kind == "other" && is_page(&pathname);
        out.push(Link { url, name, text: text.to_string(), kind, tag: tag.to_string(), page });
    };
    for (whole, inner) in find_anchors(html, &low) {
        let text = utf16_prefix(&collapse_spaces(&decode_entities(&strip_tags(&inner))), 120);
        add(&attr(&whole, "href"), "a", &text);
    }
    for (tag, text) in find_tags(html, &low, &["img", "video", "audio", "source", "embed", "track"]) {
        let mut src = attr(&text, "src");
        if src.is_empty() { src = attr(&text, "data-src"); }
        if src.is_empty() { src = attr(&text, "data-original"); }
        add(&src, &tag, "");
        if tag == "video" { add(&attr(&text, "poster"), "img", ""); }
        let mut set = attr(&text, "srcset");
        if set.is_empty() { set = attr(&text, "data-srcset"); }
        if !set.is_empty() {
            for part in set.split(',') {
                let first = part.trim_matches(is_js_space).split(is_js_space).next().unwrap_or("");
                add(first, &tag, "");
            }
        }
    }
    out
}

/// Page title (for the window heading).
pub fn page_title(html: &str) -> String {
    let low = html.to_ascii_lowercase();
    let mut i = 0;
    while let Some(p) = low[i..].find("<title") {
        let at = i + p;
        if let Some(gt) = html[at + 6..].find('>') {
            let start = at + 6 + gt + 1;
            if let Some(end) = low[start..].find("</title>") {
                return utf16_prefix(&collapse_spaces(&decode_entities(&html[start..start + end])), 150);
            }
        }
        i = at + 1;
    }
    String::new()
}

const DL_EXT: [&str; 43] = ["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "iso", "exe", "msi", "dmg", "apk", "deb", "rpm", "pkg", "pdf", "epub", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "mp4", "mkv", "avi", "mov", "webm", "flv", "m3u8", "mpd", "mp3", "flac", "wav", "m4a", "aac", "ogg", "jpg", "jpeg", "png", "gif", "webp", "torrent"];

/// Text that is exactly one http(s) link to a file (not just a web page): the link, or "".
pub fn download_link_in(text: &str) -> String {
    let t = text.trim_matches(is_js_space);
    if t.is_empty() || t.encode_utf16().count() > 2048 || t.chars().any(is_js_space) { return String::new(); }
    let l = t.to_ascii_lowercase();
    if !(l.starts_with("http://") || l.starts_with("https://")) { return String::new(); }
    let path = match urljoin::http_parts(t) { Some(p) => p.2, None => return String::new() };
    let ext = match path.rfind('.') { Some(i) => path[i + 1..].to_ascii_lowercase(), None => return String::new() };
    if DL_EXT.contains(&ext.as_str()) { t.to_string() } else { String::new() }
}
