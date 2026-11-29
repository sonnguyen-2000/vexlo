//! A list of downloads from a file the user picked (port of `parseImportList`): either a Vexlo export
//! (`{"app":"vexlo","items":[{url,filename,kind,page}]}`, or a plain array) or text with one link per line.
use serde_json::Value;
use vexlo_core::util::sanitize_filename;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportItem {
    pub url: String,
    pub filename: String,
    /// `file`, `hls` or `dash`; empty when the list does not say
    pub kind: String,
    pub page: String,
}

fn is_http_link(u: &str) -> bool {
    let l = u.to_ascii_lowercase();
    (l.starts_with("http://") || l.starts_with("https://"))
        && l.find("//")
            .map(|i| &u[i + 2..])
            .map(|rest| !rest.is_empty())
            .unwrap_or(false)
        && !u.chars().any(vexlo_core::util::is_js_space)
}

fn trim(s: &str) -> &str {
    s.trim_matches(vexlo_core::util::is_js_space)
}

pub fn parse_import_list(text: &str) -> Vec<ImportItem> {
    let raw = text.strip_prefix('\u{feff}').unwrap_or(text);
    let items: Vec<Value> = match serde_json::from_str::<Value>(raw) {
        Ok(j) => {
            let arr = match &j {
                Value::Array(a) => Some(a.clone()),
                Value::Object(o) => o.get("items").and_then(|i| i.as_array()).cloned(),
                _ => None,
            };
            match arr {
                Some(a) => a
                    .into_iter()
                    .map(|x| {
                        if let Value::String(s) = &x {
                            serde_json::json!({ "url": s })
                        } else {
                            x
                        }
                    })
                    .collect(),
                None => vec![],
            }
        }
        Err(_) => raw
            .split('\n')
            .map(|l| serde_json::json!({ "url": trim(l.trim_end_matches('\r')) }))
            .collect(),
    };
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for it in items {
        let url = it
            .get("url")
            .and_then(|u| u.as_str())
            .map(trim)
            .unwrap_or("")
            .to_string();
        if !is_http_link(&url) || !seen.insert(url.clone()) {
            continue;
        }
        let filename = it
            .get("filename")
            .and_then(|f| f.as_str())
            .map(|f| sanitize_filename(f, "download"))
            .unwrap_or_default();
        let kind = match it.get("kind").and_then(|k| k.as_str()) {
            Some(k @ ("file" | "hls" | "dash")) => k.to_string(),
            _ => String::new(),
        };
        let page = it
            .get("page")
            .and_then(|p| p.as_str())
            .filter(|p| {
                p.to_ascii_lowercase().starts_with("http://")
                    || p.to_ascii_lowercase().starts_with("https://")
            })
            .unwrap_or("")
            .to_string();
        out.push(ImportItem {
            url,
            filename,
            kind,
            page,
        });
    }
    out
}
