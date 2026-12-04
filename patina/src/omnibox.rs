//! Address-bar input classification.
use url::Url;

pub enum Resolved {
    Url(String),
    Search(String),
}

/// Decide whether typed text is a URL or a search query.
pub fn resolve(input: &str, search_template: &str) -> String {
    match classify(input) {
        Resolved::Url(u) => u,
        Resolved::Search(q) => search_template.replace("{}", &percent_encode(&q)),
    }
}

pub fn classify(input: &str) -> Resolved {
    let s = input.trim();
    if s.is_empty() {
        return Resolved::Url("about:blank".into());
    }
    // Explicit scheme (http:, https:, file:, about:, ...) but not "host:port".
    if let Ok(u) = Url::parse(s) {
        if matches!(u.scheme(), "http" | "https" | "file" | "about") {
            return Resolved::Url(s.to_string());
        }
    }
    if !s.contains(char::is_whitespace) {
        let host = s.split(['/', '?', '#']).next().unwrap_or(s);
        let bare_host = host.split(':').next().unwrap_or(host);
        if bare_host == "localhost" || bare_host.parse::<std::net::Ipv4Addr>().is_ok() {
            return Resolved::Url(format!("http://{s}"));
        }
        // "example.com", "foo.dev/path" -> URL; "hello" -> search.
        if bare_host.contains('.') && !bare_host.starts_with('.') && !bare_host.ends_with('.') {
            return Resolved::Url(format!("https://{s}"));
        }
    }
    Resolved::Search(s.to_string())
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: &str = "https://duckduckgo.com/?q={}";
    #[test]
    fn cases() {
        assert_eq!(resolve("example.com", T), "https://example.com");
        assert_eq!(resolve("localhost:3000", T), "http://localhost:3000");
        assert_eq!(resolve("https://a.b/c", T), "https://a.b/c");
        assert_eq!(resolve("rust lifetimes", T), "https://duckduckgo.com/?q=rust+lifetimes");
        assert_eq!(resolve("hello", T), "https://duckduckgo.com/?q=hello");
    }
}
