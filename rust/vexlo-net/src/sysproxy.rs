//! The proxy this computer is set to use ("system" mode of the proxy setting).
//! Windows keeps it in the registry (Settings > Network > Proxy); elsewhere the usual environment variables count.

/// The value of `name` in the output of `reg query` (`    ProxyEnable    REG_DWORD    0x1`).
pub fn reg_value(out: &str, name: &str) -> Option<String> {
    for line in out.lines() {
        let mut it = line.split_whitespace();
        if it.next() != Some(name) {
            continue;
        }
        let kind = it.next()?;
        if !kind.starts_with("REG_") {
            continue;
        }
        let pos = line.find(kind)? + kind.len();
        return Some(line[pos..].trim().to_string());
    }
    None
}

/// `ProxyServer` is `host:port` for everything, or `http=h:p;https=h:p;socks=h:p`. Returns "" when nothing is usable.
pub fn parse_proxy_server(server: &str) -> String {
    let s = server.trim();
    if s.is_empty() {
        return String::new();
    }
    if !s.contains('=') {
        return s.to_string();
    }
    let pick = |key: &str| -> Option<String> {
        s.split(';').find_map(|p| {
            let (k, v) = p.split_once('=')?;
            if k.trim().eq_ignore_ascii_case(key) && !v.trim().is_empty() {
                Some(v.trim().to_string())
            } else {
                None
            }
        })
    };
    if let Some(v) = pick("https").or_else(|| pick("http")) {
        return v;
    }
    pick("socks").map(|v| format!("socks5://{}", v)).unwrap_or_default()
}

/// Registry answer of Windows: enabled flag (`0x1`) and the server text.
pub fn from_registry(enable_out: &str, server_out: &str) -> String {
    let on = reg_value(enable_out, "ProxyEnable").map(|v| v == "0x1" || v == "1").unwrap_or(false);
    if !on {
        return String::new();
    }
    reg_value(server_out, "ProxyServer").map(|v| parse_proxy_server(&v)).unwrap_or_default()
}

pub async fn system_proxy() -> String {
    #[cfg(windows)]
    {
        async fn query(name: &str) -> String {
            let mut c = tokio::process::Command::new("reg");
            c.args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings", "/v", name]);
            c.creation_flags(0x0800_0000);
            match tokio::time::timeout(std::time::Duration::from_secs(5), c.output()).await {
                Ok(Ok(o)) => String::from_utf8_lossy(&o.stdout).to_string(),
                _ => String::new(),
            }
        }
        let enable = query("ProxyEnable").await;
        let server = query("ProxyServer").await;
        from_registry(&enable, &server)
    }
    #[cfg(not(windows))]
    {
        for k in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
            if let Ok(v) = std::env::var(k) {
                if !v.trim().is_empty() {
                    return v.trim().to_string();
                }
            }
        }
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_registry_answer() {
        let en = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings\r\n    ProxyEnable    REG_DWORD    0x1\r\n";
        let sv = "HKEY_CURRENT_USER\\x\r\n    ProxyServer    REG_SZ    127.0.0.1:8080\r\n";
        assert_eq!(from_registry(en, sv), "127.0.0.1:8080");
        let off = "    ProxyEnable    REG_DWORD    0x0\r\n";
        assert_eq!(from_registry(off, sv), "");
    }

    #[test]
    fn picks_the_right_entry_of_a_per_protocol_list() {
        assert_eq!(parse_proxy_server("http=a:1;https=b:2;socks=c:3"), "b:2");
        assert_eq!(parse_proxy_server("http=a:1;ftp=x:9"), "a:1");
        assert_eq!(parse_proxy_server("socks=c:3"), "socks5://c:3");
        assert_eq!(parse_proxy_server("ftp=x:9"), "");
        assert_eq!(parse_proxy_server(""), "");
    }
}
