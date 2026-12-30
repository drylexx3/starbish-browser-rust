//! Bookmarks and settings: pure helpers plus JSON persistence.
//! Port of `src/lib/store.js`; nothing here touches browsing history —
//! Starbish keeps none.
//!
//! The JSON shape matches the Electron version (camelCase keys:
//! `addedAt`, `shieldEnabled`, ...), so a store file can move between
//! versions. Loading is tolerant: a missing/corrupt file yields defaults,
//! and a partially valid file salvages what it can, field by field,
//! with the same rules as `cleanSettings`/`cleanBookmark` in store.js.

use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

const NEWTAB_URL: &str = "starbish://newtab";
const MAX_TITLE_CHARS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bookmark {
    pub title: String,
    pub url: String,
    pub added_at: i64,
}

fn default_true() -> bool {
    true
}

fn default_zoom() -> f64 {
    1.0
}

fn default_home_page() -> String {
    NEWTAB_URL.to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "default_true")]
    pub shield_enabled: bool,
    #[serde(default = "default_true")]
    pub bookmarks_bar: bool,
    #[serde(default = "default_zoom")]
    pub default_zoom: f64,
    #[serde(default = "default_home_page")]
    pub home_page: String,
    /// Modo Rewards: APAGADO por defecto. Activarlo asocia las búsquedas
    /// a la cuenta Microsoft pa' sumar puntos; ver rewards.rs.
    #[serde(default)]
    pub rewards_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            shield_enabled: true,
            bookmarks_bar: true,
            default_zoom: 1.0,
            home_page: default_home_page(),
            rewards_enabled: false,
        }
    }
}

impl Settings {
    /// Sanitize in place of `cleanSettings`: zoom must be finite and in
    /// [0.5, 2] (else 1.0) and the home page must be a safe URL.
    pub fn clean(&self) -> Settings {
        Settings {
            shield_enabled: self.shield_enabled,
            bookmarks_bar: self.bookmarks_bar,
            default_zoom: clean_zoom(self.default_zoom),
            home_page: clean_home_page(&self.home_page),
            rewards_enabled: self.rewards_enabled,
        }
    }
}

fn clean_zoom(zoom: f64) -> f64 {
    if zoom.is_finite() && (0.5..=2.0).contains(&zoom) {
        zoom
    } else {
        1.0
    }
}

fn truncate_title(title: &str) -> String {
    title.trim().chars().take(MAX_TITLE_CHARS).collect()
}

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Validate/normalize a bookmark. Only http(s) URLs are accepted; the URL
/// is stored in normalized form (e.g. `https://example.com` gains a `/`),
/// an empty title falls back to the hostname, titles are trimmed and
/// capped at 200 chars, and `added_at == 0` means "now" (as in store.js,
/// where a missing/zero addedAt became Date.now()).
pub fn clean_bookmark(title: &str, url: &str, added_at: i64) -> Option<Bookmark> {
    let parsed = url::Url::parse(url).ok()?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return None;
    }
    let host = parsed.host_str().unwrap_or("");
    let title = truncate_title(title);
    Some(Bookmark {
        title: if title.is_empty() {
            host.to_string()
        } else {
            title
        },
        url: parsed.to_string(),
        added_at: if added_at == 0 { now_millis() } else { added_at },
    })
}

/// Add a bookmark (cleaned first, deduped by normalized URL).
/// Returns true when it was actually added.
pub fn add_bookmark(list: &mut Vec<Bookmark>, bookmark: Bookmark) -> bool {
    let Some(bm) = clean_bookmark(&bookmark.title, &bookmark.url, bookmark.added_at) else {
        return false;
    };
    if list.iter().any(|b| b.url == bm.url) {
        return false;
    }
    list.push(bm);
    true
}

pub fn remove_bookmark(list: &mut Vec<Bookmark>, url: &str) -> bool {
    let before = list.len();
    list.retain(|b| b.url != url);
    list.len() != before
}

pub fn rename_bookmark(list: &mut Vec<Bookmark>, url: &str, title: &str) -> bool {
    let clean = truncate_title(title);
    if clean.is_empty() {
        return false;
    }
    let mut renamed = false;
    for b in list.iter_mut() {
        if b.url == url {
            b.title = clean.clone();
            renamed = true;
        }
    }
    renamed
}

/// Case-insensitive substring search over title and URL;
/// an empty query returns every bookmark.
pub fn search_bookmarks(list: &[Bookmark], query: &str) -> Vec<Bookmark> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return list.to_vec();
    }
    list.iter()
        .filter(|b| {
            b.title.to_lowercase().contains(&q) || b.url.to_lowercase().contains(&q)
        })
        .cloned()
        .collect()
}

pub fn is_bookmarked(list: &[Bookmark], url: &str) -> bool {
    list.iter().any(|b| b.url == url)
}

/// Only starbish://newtab, starbish://search or an http(s) URL are valid
/// home pages; anything else falls back to the new tab page.
pub fn clean_home_page(value: &str) -> String {
    let v = value.trim();
    if v == NEWTAB_URL || v == "starbish://search" {
        return v.to_string();
    }
    if let Ok(u) = url::Url::parse(v) {
        if u.scheme() == "https" || u.scheme() == "http" {
            return u.to_string();
        }
    }
    NEWTAB_URL.to_string()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
    #[serde(default)]
    pub settings: Settings,
}

impl Store {
    /// Load from disk, tolerating every failure: a missing or corrupt
    /// file yields a default store; a partially valid file salvages the
    /// bookmarks/settings it can (same per-field rules as store.js, so
    /// e.g. `"rewardsEnabled": "yes"` reads as false, not as an error).
    pub fn load(path: &Path) -> Store {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Store::default();
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return Store::default();
        };
        Store {
            bookmarks: salvage_bookmarks(value.get("bookmarks")),
            settings: salvage_settings(value.get("settings")),
        }
    }

    /// Save as pretty JSON, atomically: write a temp file in the same
    /// directory, fsync, then rename over the target.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let tmp = tmp_path(path);
        {
            use std::io::Write;
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(json.as_bytes())?;
            file.write_all(b"\n")?;
            file.sync_all()?;
        }
        match std::fs::rename(&tmp, path) {
            Ok(()) => Ok(()),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                Err(e)
            }
        }
    }
}

fn tmp_path(path: &Path) -> std::path::PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "store".to_string());
    let tmp_name = format!(".{name}.tmp-{}", std::process::id());
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(tmp_name),
        _ => std::path::PathBuf::from(tmp_name),
    }
}

fn salvage_bookmarks(value: Option<&serde_json::Value>) -> Vec<Bookmark> {
    let mut out: Vec<Bookmark> = Vec::new();
    let Some(items) = value.and_then(|v| v.as_array()) else {
        return out;
    };
    for item in items {
        let Some(url) = item.get("url").and_then(|v| v.as_str()) else {
            continue;
        };
        let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let added_at = item
            .get("addedAt")
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
            .unwrap_or(0);
        if let Some(bm) = clean_bookmark(title, url, added_at) {
            if !out.iter().any(|b| b.url == bm.url) {
                out.push(bm);
            }
        }
    }
    out
}

fn salvage_settings(value: Option<&serde_json::Value>) -> Settings {
    let get = |key: &str| value.and_then(|v| v.get(key));
    Settings {
        // store.js: on unless explicitly false.
        shield_enabled: get("shieldEnabled") != Some(&serde_json::Value::Bool(false)),
        bookmarks_bar: get("bookmarksBar") != Some(&serde_json::Value::Bool(false)),
        default_zoom: clean_zoom(
            get("defaultZoom")
                .and_then(|v| v.as_f64())
                .unwrap_or(f64::NAN),
        ),
        home_page: clean_home_page(
            get("homePage").and_then(|v| v.as_str()).unwrap_or(""),
        ),
        // store.js: only a literal true enables Rewards.
        rewards_enabled: get("rewardsEnabled") == Some(&serde_json::Value::Bool(true)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bm(title: &str, url: &str) -> Bookmark {
        Bookmark {
            title: title.to_string(),
            url: url.to_string(),
            added_at: 1_700_000_000_000,
        }
    }

    #[test]
    fn add_bookmark_adds_and_dedupes_by_url() {
        let mut list = Vec::new();
        assert!(add_bookmark(&mut list, bm("Bing", "https://www.bing.com")));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].url, "https://www.bing.com/");
        assert!(!add_bookmark(
            &mut list,
            bm("Bing otra vez", "https://www.bing.com/")
        ));
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn bookmarks_reject_non_http_urls() {
        assert_eq!(clean_bookmark("x", "file:///etc/passwd", 1), None);
        assert_eq!(clean_bookmark("x", "javascript:alert(1)", 1), None);
        let mut list = Vec::new();
        assert!(!add_bookmark(&mut list, bm("x", "starbish://newtab")));
        assert!(list.is_empty());
    }

    #[test]
    fn clean_bookmark_title_fallback_and_cap() {
        let b = clean_bookmark("  ", "https://example.com/x", 42).expect("valid");
        assert_eq!(b.title, "example.com");
        assert_eq!(b.added_at, 42);
        let long = "a".repeat(300);
        let b = clean_bookmark(&long, "https://example.com", 42).expect("valid");
        assert_eq!(b.title.chars().count(), 200);
    }

    #[test]
    fn remove_bookmark_and_is_bookmarked() {
        let mut list = Vec::new();
        assert!(add_bookmark(&mut list, bm("Wiki", "https://es.wikipedia.org")));
        assert!(is_bookmarked(&list, "https://es.wikipedia.org/"));
        assert!(remove_bookmark(&mut list, "https://es.wikipedia.org/"));
        assert!(list.is_empty());
        assert!(!remove_bookmark(&mut list, "https://es.wikipedia.org/"));
    }

    #[test]
    fn settings_defaults_shield_and_bookmarks_bar_on() {
        let d = Settings {
            shield_enabled: true,
            bookmarks_bar: true,
            default_zoom: 1.0,
            home_page: "starbish://newtab".to_string(),
            rewards_enabled: false,
        };
        assert_eq!(Settings::default(), d);
        assert_eq!(Settings::default().clean(), d);
        // Partial/mistyped JSON salvages like cleanSettings did.
        let s = salvage_settings(Some(&serde_json::json!({ "shieldEnabled": false })));
        assert_eq!(s, Settings { shield_enabled: false, ..d.clone() });
        let s = salvage_settings(Some(
            &serde_json::json!({ "bookmarksBar": false, "junk": 1 }),
        ));
        assert_eq!(s, Settings { bookmarks_bar: false, ..d.clone() });
        let s = salvage_settings(Some(&serde_json::json!({ "defaultZoom": 1.25 })));
        assert_eq!(s.default_zoom, 1.25);
        let s = salvage_settings(Some(&serde_json::json!({ "defaultZoom": 9 })));
        assert_eq!(s.default_zoom, 1.0);
        let s = salvage_settings(Some(
            &serde_json::json!({ "homePage": "https://example.com" }),
        ));
        assert_eq!(s.home_page, "https://example.com/");
        let s = salvage_settings(Some(
            &serde_json::json!({ "homePage": "javascript:alert(1)" }),
        ));
        assert_eq!(s.home_page, "starbish://newtab");
        let s = salvage_settings(Some(
            &serde_json::json!({ "homePage": "starbish://search" }),
        ));
        assert_eq!(s.home_page, "starbish://search");
    }

    #[test]
    fn rewards_off_unless_literal_true() {
        for value in [
            serde_json::json!({}),
            serde_json::json!({ "rewardsEnabled": "yes" }),
            serde_json::json!({ "rewardsEnabled": 1 }),
        ] {
            assert!(!salvage_settings(Some(&value)).rewards_enabled);
        }
        let s = salvage_settings(Some(&serde_json::json!({ "rewardsEnabled": true })));
        assert!(s.rewards_enabled);
    }

    #[test]
    fn rename_bookmark_and_search_bookmarks() {
        let mut list = Vec::new();
        assert!(add_bookmark(&mut list, bm("Wiki", "https://es.wikipedia.org")));
        assert!(add_bookmark(&mut list, bm("GitHub", "https://github.com")));
        assert!(rename_bookmark(
            &mut list,
            "https://es.wikipedia.org/",
            "  Wikipedia ES  "
        ));
        assert_eq!(list[0].title, "Wikipedia ES");
        assert!(!rename_bookmark(&mut list, "https://nope.example/", "x"));
        assert!(!rename_bookmark(&mut list, "https://github.com/", "   "));
        assert_eq!(search_bookmarks(&list, "wiki").len(), 1);
        assert_eq!(search_bookmarks(&list, "github.com").len(), 1);
        assert_eq!(search_bookmarks(&list, "").len(), 2);
    }

    #[test]
    fn json_uses_camel_case_keys() {
        let store = Store::default();
        let json = serde_json::to_string(&store).expect("serialize");
        assert!(json.contains("\"shieldEnabled\":true"), "{json}");
        assert!(json.contains("\"rewardsEnabled\":false"), "{json}");
        let b = bm("Wiki", "https://es.wikipedia.org/");
        let json = serde_json::to_string(&b).expect("serialize");
        assert!(json.contains("\"addedAt\":1700000000000"), "{json}");
    }

    #[test]
    fn save_load_roundtrip_and_tolerant_load() {
        let dir = std::env::temp_dir().join(format!(
            "starbish-store-test-{}",
            std::process::id()
        ));
        let path = dir.join("store.json");

        // Missing file -> defaults.
        assert_eq!(Store::load(&path), Store::default());

        let mut store = Store::default();
        assert!(add_bookmark(
            &mut store.bookmarks,
            bm("Wiki", "https://es.wikipedia.org")
        ));
        store.settings.rewards_enabled = true;
        store.save(&path).expect("save");
        assert_eq!(Store::load(&path), store);
        // No temp file left behind.
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .expect("read dir")
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty());

        // Corrupt file -> defaults, no panic.
        std::fs::write(&path, "{ not json").expect("write corrupt");
        assert_eq!(Store::load(&path), Store::default());

        // Partially valid: bad bookmark dropped, good one kept, settings salvaged.
        std::fs::write(
            &path,
            r#"{"bookmarks":[
                   {"title":"Wiki","url":"https://es.wikipedia.org","addedAt":5},
                   {"title":"Bad","url":"file:///etc/passwd","addedAt":5},
                   {"title":"Dup","url":"https://es.wikipedia.org/","addedAt":6}],
                 "settings":{"shieldEnabled":false,"rewardsEnabled":"yes"}}"#,
        )
        .expect("write partial");
        let loaded = Store::load(&path);
        assert_eq!(loaded.bookmarks.len(), 1);
        assert_eq!(loaded.bookmarks[0].added_at, 5);
        assert!(!loaded.settings.shield_enabled);
        assert!(!loaded.settings.rewards_enabled);
        assert!(loaded.settings.bookmarks_bar);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
