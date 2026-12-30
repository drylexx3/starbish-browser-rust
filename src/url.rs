//! URL handling for the omnibox: normalization, safety checks, security
//! state and zoom steps. Pure port of `src/lib/url.js` from the Electron
//! version; same semantics (dangerous schemes become a Starbish search,
//! local hosts get http, everything else https).

pub const NEWTAB_URL: &str = "starbish://newtab";
pub const SEARCH_URL: &str = "starbish://search";

const INTERNAL_HOSTS: [&str; 5] = ["newtab", "search", "settings", "bookmarks", "shortcuts"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecurityState {
    Internal,
    Secure,
    Local,
    Insecure,
}

/// Build an internal search URL: `starbish://search?q=..[&type=..][&fresh=..][&page=..]`.
/// `kind` of `""` or `"all"` and empty `freshness` are omitted; `page` is
/// only included when greater than 1. The search lives on starbish://search,
/// never on bing.com (Bing is only the engine behind it).
pub fn search_url(query: &str, page: u32, kind: &str, freshness: &str) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    serializer.append_pair("q", query);
    if !kind.is_empty() && kind != "all" {
        serializer.append_pair("type", kind);
    }
    if !freshness.is_empty() {
        serializer.append_pair("fresh", freshness);
    }
    if page > 1 {
        serializer.append_pair("page", &page.to_string());
    }
    format!("{SEARCH_URL}?{}", serializer.finish())
}

pub fn is_search_url(value: &str) -> bool {
    match url::Url::parse(value) {
        Ok(u) => u.scheme() == "starbish" && u.host_str() == Some("search"),
        Err(_) => false,
    }
}

/// True for starbish:// URLs whose host is one of the internal pages
/// (newtab, search, settings, bookmarks, shortcuts).
pub fn is_internal_url(value: &str) -> bool {
    match url::Url::parse(value) {
        Ok(u) => {
            u.scheme() == "starbish"
                && u.host_str().is_some_and(|h| INTERNAL_HOSTS.contains(&h))
        }
        Err(_) => false,
    }
}

/// Schemes the omnibox / window.open are allowed to navigate to.
/// file:, javascript:, data:, chrome:, devtools: etc. are never accepted
/// from typed input or from web content.
pub fn is_safe_url(value: &str) -> bool {
    let Ok(u) = url::Url::parse(value) else {
        return false;
    };
    match u.scheme() {
        "about" => u.as_str() == "about:blank",
        "starbish" => u.host_str().is_some_and(|h| INTERNAL_HOSTS.contains(&h)),
        "http" | "https" => true,
        _ => false,
    }
}

/// Whether bare omnibox input looks like a host: `localhost[:port][/path]`,
/// IPv4, or `domain.tld[:port][/path]` with a TLD of 2+ letters, no spaces.
pub fn looks_like_host(input: &str) -> bool {
    if input.is_empty() || input.chars().any(char::is_whitespace) {
        return false;
    }
    let authority = match input.find(['/', '?', '#']) {
        Some(i) => &input[..i],
        None => input,
    };
    let host = match authority.rsplit_once(':') {
        Some((host, port)) => {
            if host.contains(':')
                || port.is_empty()
                || port.len() > 5
                || !port.bytes().all(|b| b.is_ascii_digit())
            {
                return false;
            }
            host
        }
        None => authority,
    };
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() == 4
        && labels.iter().all(|l| {
            !l.is_empty() && l.len() <= 3 && l.bytes().all(|b| b.is_ascii_digit())
        })
    {
        return true;
    }
    labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        && labels
            .last()
            .is_some_and(|tld| tld.len() >= 2 && tld.bytes().all(|b| b.is_ascii_alphabetic()))
}

fn is_local_host_input(input: &str) -> bool {
    let lower = input.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("localhost") {
        if rest.is_empty() || rest.starts_with([':', '/', '?', '#']) {
            return true;
        }
    }
    is_private_ip_prefix(&lower)
}

fn is_private_ip_prefix(s: &str) -> bool {
    if s.starts_with("127.") || s.starts_with("10.") || s.starts_with("192.168.") {
        return true;
    }
    if let Some(rest) = s.strip_prefix("172.") {
        if let Some((second, _)) = rest.split_once('.') {
            if let Ok(n) = second.parse::<u32>() {
                return (16..=31).contains(&n);
            }
        }
    }
    false
}

/// `starbish://(settings|bookmarks|shortcuts)/?(#[a-z0-9-]+)?`, case-insensitive.
fn normalize_internal(input: &str) -> Option<String> {
    let lower = input.to_ascii_lowercase();
    let rest = lower.strip_prefix("starbish://")?;
    let (host, tail) = match rest.find(['/', '#']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if !matches!(host, "settings" | "bookmarks" | "shortcuts") {
        return None;
    }
    let fragment = match tail.strip_prefix('/') {
        Some(after_slash) => after_slash,
        None => tail,
    };
    if fragment.is_empty() {
        return Some(format!("starbish://{host}"));
    }
    let name = fragment.strip_prefix('#')?;
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    Some(format!("starbish://{host}#{name}"))
}

/// Turn omnibox input into a navigable URL.
/// - Explicit http(s) URLs pass through.
/// - Bare hosts get https:// (http:// only for localhost / private IPs).
/// - Anything else (including file:, javascript:, data:) becomes a Starbish search.
pub fn normalize_input(raw: &str) -> String {
    let input = raw.trim();
    if input.is_empty() || input == NEWTAB_URL {
        return NEWTAB_URL.to_string();
    }
    if is_search_url(input) {
        return input.to_string();
    }
    if let Some(internal) = normalize_internal(input) {
        return internal;
    }

    let lower = input.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return match url::Url::parse(input) {
            Ok(u) => u.to_string(),
            Err(_) => search_url(input, 1, "", ""),
        };
    }

    if looks_like_host(input) {
        let scheme = if is_local_host_input(input) {
            "http://"
        } else {
            "https://"
        };
        return match url::Url::parse(&format!("{scheme}{input}")) {
            Ok(u) => u.to_string(),
            Err(_) => search_url(input, 1, "", ""),
        };
    }

    search_url(input, 1, "", "")
}

pub fn security_state(value: &str) -> SecurityState {
    if value.is_empty() || value == NEWTAB_URL || value.starts_with("file://") {
        return SecurityState::Internal;
    }
    let Ok(u) = url::Url::parse(value) else {
        return SecurityState::Internal;
    };
    match u.scheme() {
        "https" => SecurityState::Secure,
        "http" => {
            let host = u.host_str().unwrap_or("");
            // NOTE: url.js used a bare `^localhost` prefix, which also
            // matched e.g. localhost.evil.com; require a real boundary.
            if host == "localhost" || host.ends_with(".localhost") || is_private_ip_prefix(host) {
                SecurityState::Local
            } else {
                SecurityState::Insecure
            }
        }
        _ => SecurityState::Internal,
    }
}

/// Hostname of a URL for display purposes (`www.` is kept as-is);
/// empty string when the URL has no host or does not parse.
pub fn domain_of(value: &str) -> String {
    match url::Url::parse(value) {
        Ok(u) => u.host_str().unwrap_or("").to_string(),
        Err(_) => String::new(),
    }
}

pub const ZOOM_STEPS: &[f64] = &[
    0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0,
];

/// Next zoom step up (`direction > 0`) or down, clamped at both ends.
/// A zero/NaN `current` counts as 1.0, as in url.js.
pub fn next_zoom(current: f64, direction: i32) -> f64 {
    let cur = if current == 0.0 || current.is_nan() {
        1.0
    } else {
        current
    };
    if direction > 0 {
        ZOOM_STEPS
            .iter()
            .copied()
            .find(|z| *z > cur + 0.001)
            .unwrap_or_else(|| ZOOM_STEPS[ZOOM_STEPS.len() - 1])
    } else {
        ZOOM_STEPS
            .iter()
            .rev()
            .copied()
            .find(|z| *z < cur - 0.001)
            .unwrap_or(ZOOM_STEPS[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_opens_new_tab() {
        assert_eq!(normalize_input(""), NEWTAB_URL);
        assert_eq!(normalize_input("   "), NEWTAB_URL);
    }

    #[test]
    fn explicit_https_url_passes_through() {
        assert_eq!(
            normalize_input("https://example.com/a?b=1"),
            "https://example.com/a?b=1"
        );
    }

    #[test]
    fn bare_domain_gets_https() {
        assert_eq!(normalize_input("example.com"), "https://example.com/");
        assert_eq!(
            normalize_input("es.wikipedia.org/wiki/Orca"),
            "https://es.wikipedia.org/wiki/Orca"
        );
    }

    #[test]
    fn localhost_and_private_ips_get_http() {
        assert_eq!(normalize_input("localhost:3000"), "http://localhost:3000/");
        assert_eq!(
            normalize_input("192.168.1.10:8080/x"),
            "http://192.168.1.10:8080/x"
        );
        assert_eq!(normalize_input("127.0.0.1:5173"), "http://127.0.0.1:5173/");
        assert_eq!(normalize_input("172.16.0.5"), "http://172.16.0.5/");
        // Public IPs and non-private 172.x get https.
        assert_eq!(normalize_input("8.8.8.8"), "https://8.8.8.8/");
        assert_eq!(normalize_input("172.32.0.5"), "https://172.32.0.5/");
    }

    #[test]
    fn plain_words_become_starbish_search_never_bing() {
        assert_eq!(
            normalize_input("orca asesina"),
            "starbish://search?q=orca+asesina"
        );
        assert_eq!(
            normalize_input("qué es dns"),
            "starbish://search?q=qu%C3%A9+es+dns"
        );
        assert!(!normalize_input("orca asesina").contains("bing.com"));
    }

    #[test]
    fn dangerous_schemes_become_searches() {
        for input in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,hi",
            "chrome://settings",
        ] {
            let out = normalize_input(input);
            assert!(out.starts_with("starbish://search?q="), "{input} -> {out}");
        }
    }

    #[test]
    fn search_url_builds_internal_pages_with_pagination() {
        assert_eq!(search_url("orca", 1, "", ""), "starbish://search?q=orca");
        assert_eq!(
            search_url("orca", 3, "", ""),
            "starbish://search?q=orca&page=3"
        );
        assert_eq!(
            search_url("orca", 2, "images", ""),
            "starbish://search?q=orca&type=images&page=2"
        );
        assert_eq!(
            search_url("orca", 1, "all", "week"),
            "starbish://search?q=orca&fresh=week"
        );
        assert!(is_search_url("starbish://search?q=orca"));
        assert!(!is_search_url("https://www.bing.com/search?q=orca"));
        assert_eq!(
            normalize_input("starbish://search?q=orca&page=2"),
            "starbish://search?q=orca&page=2"
        );
    }

    #[test]
    fn is_safe_url_only_allows_http_https_about_blank_and_internal() {
        assert!(is_safe_url("starbish://search?q=orca"));
        assert!(is_safe_url("starbish://newtab"));
        assert!(!is_safe_url("starbish://api/suggest?q=orca"));
        assert!(is_safe_url("starbish://settings"));
        assert!(is_safe_url("starbish://bookmarks"));
        assert!(is_safe_url("starbish://shortcuts"));
        assert_eq!(normalize_input("starbish://settings"), "starbish://settings");
        assert_eq!(
            normalize_input("starbish://settings#rewards"),
            "starbish://settings#rewards"
        );
        assert!(is_safe_url("https://example.com"));
        assert!(is_safe_url("http://example.com"));
        assert!(is_safe_url("about:blank"));
        assert!(!is_safe_url("file:///etc/passwd"));
        assert!(!is_safe_url("javascript:alert(1)"));
        assert!(!is_safe_url("not a url"));
    }

    #[test]
    fn looks_like_host_cases() {
        assert!(looks_like_host("example.com"));
        assert!(looks_like_host("es.wikipedia.org/wiki/Orca"));
        assert!(looks_like_host("localhost"));
        assert!(looks_like_host("localhost:3000/x"));
        assert!(looks_like_host("192.168.1.10:8080"));
        assert!(!looks_like_host("orca asesina"));
        assert!(!looks_like_host("example"));
        assert!(!looks_like_host("example.c"));
        assert!(!looks_like_host("-bad-.com:999999"));
        assert!(!looks_like_host("exa_mple.com"));
        assert!(!looks_like_host(""));
    }

    #[test]
    fn security_state_classifies_urls() {
        assert_eq!(security_state("https://example.com"), SecurityState::Secure);
        assert_eq!(
            security_state("http://example.com"),
            SecurityState::Insecure
        );
        assert_eq!(
            security_state("http://localhost:3000"),
            SecurityState::Local
        );
        assert_eq!(
            security_state("http://192.168.1.10/x"),
            SecurityState::Local
        );
        assert_eq!(security_state(NEWTAB_URL), SecurityState::Internal);
        assert_eq!(security_state(""), SecurityState::Internal);
        assert_eq!(security_state("file:///etc/passwd"), SecurityState::Internal);
        assert_eq!(security_state("not a url"), SecurityState::Internal);
    }

    #[test]
    fn domain_and_internal_helpers() {
        assert_eq!(domain_of("https://www.example.com/a?b=1"), "www.example.com");
        assert_eq!(domain_of("https://es.wikipedia.org/wiki/Orca"), "es.wikipedia.org");
        assert_eq!(domain_of("about:blank"), "");
        assert_eq!(domain_of("not a url"), "");
        assert!(is_internal_url("starbish://newtab"));
        assert!(is_internal_url("starbish://settings#rewards"));
        assert!(!is_internal_url("starbish://api/suggest"));
        assert!(!is_internal_url("https://example.com"));
    }

    #[test]
    fn zoom_steps_clamp_at_both_ends() {
        assert_eq!(next_zoom(1.0, 1), 1.1);
        assert_eq!(next_zoom(1.0, -1), 0.9);
        assert_eq!(next_zoom(5.0, 1), 5.0);
        assert_eq!(next_zoom(0.25, -1), 0.25);
        assert_eq!(next_zoom(0.0, 1), 1.1);
    }
}
