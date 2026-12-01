//! "Get links from page": fetch a web page and list the downloads in it (the finding itself is `vexlo_core::grab`).
use serde_json::{json, Value};
use std::time::Duration;
use vexlo_core::grab::{extract_page_links, page_title};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";
const MAX_PAGE: usize = 12 * 1024 * 1024;

fn is_http(u: &str) -> bool {
    let l = u.to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://")
}

/// `{ok, url, title, items}` or `{error: url | http | notpage | timeout | net}`.
pub async fn scan_page(client: &reqwest::Client, raw: &str) -> Value {
    let url = raw.trim();
    if !is_http(url) {
        return json!({ "error": "url" });
    }
    let fetch = async {
        let res = client
            .get(url)
            .header("user-agent", UA)
            .header("accept", "text/html,application/xhtml+xml,*/*;q=0.8")
            .send()
            .await
            .map_err(|e| json!({ "error": "net", "message": e.to_string() }))?;
        if !res.status().is_success() {
            return Err(json!({ "error": "http", "status": res.status().as_u16() }));
        }
        let ty = res.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let lower = ty.to_ascii_lowercase();
        if !ty.is_empty() && !(lower.contains("html") || lower.contains("xml") || lower.contains("text")) {
            return Err(json!({ "error": "notpage", "type": ty }));
        }
        let final_url = res.url().to_string();
        let body = res.bytes().await.map_err(|e| json!({ "error": "net", "message": e.to_string() }))?;
        let body = &body[..body.len().min(MAX_PAGE)];
        Ok((final_url, String::from_utf8_lossy(body).to_string()))
    };
    match tokio::time::timeout(Duration::from_secs(25), fetch).await {
        Err(_) => json!({ "error": "timeout" }),
        Ok(Err(e)) => e,
        Ok(Ok((final_url, html))) => {
            let items: Vec<Value> = extract_page_links(&html, &final_url)
                .into_iter()
                .take(5000)
                .map(|l| json!({ "url": l.url, "name": l.name, "text": l.text, "type": l.kind, "tag": l.tag, "page": l.page }))
                .collect();
            json!({ "ok": true, "url": final_url, "title": page_title(&html), "items": items })
        }
    }
}
