//! Google Drive's "can't scan this file for viruses" page: big files answer with a web page holding a form
//! (`id`, `export`, `confirm`, `uuid`...). Sending that form (a plain GET) gives the real file.
use crate::fetch::fetch_bytes;
use reqwest::Url;
use std::collections::HashMap;

pub fn is_drive_host(url: &str) -> bool {
    match Url::parse(url).ok().and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase())) {
        Some(h) => h == "drive.google.com" || h == "docs.google.com" || h.ends_with(".usercontent.google.com") || h == "drive.usercontent.google.com",
        None => false,
    }
}

fn unescape(s: &str) -> String {
    s.replace("&amp;", "&").replace("&#39;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">")
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let at = from + i;
        let before_ok = at == 0 || !lower.as_bytes()[at - 1].is_ascii_alphanumeric() && lower.as_bytes()[at - 1] != b'-';
        let rest = &tag[at + name.len()..];
        let t = rest.trim_start();
        if before_ok && t.starts_with('=') {
            let v = t[1..].trim_start();
            let q = v.chars().next()?;
            if q == '"' || q == '\'' {
                let end = v[1..].find(q)?;
                return Some(unescape(&v[1..1 + end]));
            }
            let end = v.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(v.len());
            return Some(unescape(&v[..end]));
        }
        from = at + name.len();
    }
    None
}

/// The address to ask for after the warning page, or None when the page is not that one.
pub fn confirm_url(html: &str, base: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    // the form of the current page
    let mut pos = 0;
    while let Some(i) = lower[pos..].find("<form") {
        let start = pos + i;
        let end = lower[start..].find("</form>").map(|e| start + e)?;
        let form = &html[start..end];
        let head_end = form.find('>')?;
        let action = attr(&form[..=head_end], "action").unwrap_or_default();
        let mut pairs: Vec<(String, String)> = vec![];
        let fl = form.to_ascii_lowercase();
        let mut p = 0;
        while let Some(j) = fl[p..].find("<input") {
            let s = p + j;
            let e = fl[s..].find('>').map(|x| s + x).unwrap_or(fl.len() - 1);
            let tag = &form[s..=e];
            if let Some(n) = attr(tag, "name") {
                pairs.push((n, attr(tag, "value").unwrap_or_default()));
            }
            p = e + 1;
        }
        if !action.is_empty() && pairs.iter().any(|(k, _)| k == "id") && pairs.iter().any(|(k, _)| k == "confirm" || k == "uuid") {
            let mut u = Url::parse(base).ok()?.join(&action).ok()?;
            u.set_query(None);
            u.query_pairs_mut().extend_pairs(pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            return Some(u.to_string());
        }
        pos = end;
    }
    // the older page: a link "/uc?export=download&confirm=...&id=..."
    let mut p = 0;
    while let Some(j) = lower[p..].find("href=") {
        let s = p + j;
        let rest = &html[s..];
        if let Some(h) = attr(&format!("a {}", &rest[..rest.len().min(2000)]), "href") {
            if h.contains("export=download") && h.contains("confirm=") {
                return Url::parse(base).ok()?.join(&h).ok().map(|u| u.to_string());
            }
        }
        p = s + 5;
    }
    None
}

/// For a Drive address that answered with the warning page: the address of the real file.
pub async fn resolve(client: &reqwest::Client, url: &str, headers: &HashMap<String, String>) -> Option<String> {
    if !is_drive_host(url) {
        return None;
    }
    let (body, final_url) = fetch_bytes(client, url, headers).await.ok()?;
    let html = String::from_utf8_lossy(&body[..body.len().min(1_000_000)]).to_string();
    confirm_url(&html, &final_url)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<html><body><p>Google Drive can't scan this file</p><form id="download-form" action="https://drive.usercontent.google.com/download" method="get"><input type="submit" value="Download anyway"><input type="hidden" name="id" value="1vX7"><input type="hidden" name="export" value="download"><input type="hidden" name="authuser" value="0"><input type="hidden" name="confirm" value="t"><input type="hidden" name="uuid" value="abc-123"></form></body></html>"#;

    #[test]
    fn builds_the_confirmed_address_from_the_form() {
        let u = confirm_url(PAGE, "https://drive.usercontent.google.com/download?id=1vX7&export=download&authuser=0").unwrap();
        assert_eq!(u, "https://drive.usercontent.google.com/download?id=1vX7&export=download&authuser=0&confirm=t&uuid=abc-123");
    }

    #[test]
    fn reads_the_old_link_page() {
        let html = r#"<a id="uc-download-link" href="/uc?export=download&amp;confirm=Xy9z&amp;id=FILE">Download anyway</a>"#;
        let u = confirm_url(html, "https://drive.google.com/uc?export=download&id=FILE").unwrap();
        assert_eq!(u, "https://drive.google.com/uc?export=download&confirm=Xy9z&id=FILE");
    }

    #[test]
    fn other_pages_are_left_alone() {
        assert!(confirm_url("<html><form action=\"/login\"><input name=\"user\"></form></html>", "https://x.test/").is_none());
        assert!(is_drive_host("https://drive.usercontent.google.com/download?id=1"));
        assert!(!is_drive_host("https://example.com/drive.google.com"));
    }
}
