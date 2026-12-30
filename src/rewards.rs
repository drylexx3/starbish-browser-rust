//! Modo Rewards (opt-in): Microsoft Rewards da puntos por buscar en Bing
//! con la cuenta Microsoft iniciada. Starbish busca anónimo y amnésico por
//! defecto, así que no acredita nada. Si el usuario activa este modo, la
//! sesión de Microsoft vive en una partición persistente separada y
//! aislada y SOLO las peticiones de búsqueda/sugerencias a Bing llevan
//! esas cookies. La página de resultados sigue siendo Starbish; nunca se
//! navega a bing.com. El resto de la navegación sigue amnésica.
//!
//! Starbish nunca ve ni guarda la contraseña: el login ocurre en la
//! página real de Microsoft dentro de esa partición.
//!
//! Intercambio honesto: con Rewards activo, tus búsquedas van asociadas a
//! tu cuenta Microsoft. Recompensa o anonimato: las dos no van juntas.
//!
//! This module is the pure state logic ported from `src/lib/rewards.js`;
//! cookie storage / network plumbing lives in the integrator.

pub const REWARDS_HOME_URL: &str = "https://rewards.bing.com/";
/// rewards.bing.com redirects to the real Microsoft login when signed out.
pub const REWARDS_LOGIN_URL: &str = "https://rewards.bing.com/";

/// Cookies that only exist with a Microsoft session signed in on
/// Bing/Rewards. `_U` is Bing's auth cookie; `RPSSecAuth`/`RPSAuth` are
/// the Rewards/Live ones. MUID and friends do NOT count: they also exist
/// anonymously.
pub const AUTH_COOKIE_NAMES: &[&str] = &["_U", "_C_Auth", "RPSSecAuth", "RPSAuth"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewardsState {
    /// Mode off (the default): searches are anonymous, nothing credited.
    Off,
    /// Mode on but no Microsoft session yet.
    OnNoSession,
    /// Mode on and signed in: search requests may carry the cookies.
    SignedIn,
}

/// Combine the opt-in setting with session detection. Cookies only travel
/// with the mode on AND a session present (`shouldUseRewards` in rewards.js).
pub fn state(enabled: bool, has_auth_cookie: bool) -> RewardsState {
    match (enabled, has_auth_cookie) {
        (false, _) => RewardsState::Off,
        (true, false) => RewardsState::OnNoSession,
        (true, true) => RewardsState::SignedIn,
    }
}

/// Exact, case-sensitive match against the known Microsoft auth cookie
/// names. The caller must still check the cookie's domain (bing.com /
/// microsoft.com / live.com / microsoftonline.com) and that its value is
/// non-empty, as `isSignedIn` did in rewards.js.
pub fn is_auth_cookie_name(name: &str) -> bool {
    AUTH_COOKIE_NAMES.contains(&name)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RewardsPoints {
    pub points: Option<u64>,
    pub daily_done: Option<u64>,
    pub daily_total: Option<u64>,
}

fn to_points(raw: &str) -> Option<u64> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let n: u64 = digits.parse().ok()?;
    if n <= 10_000_000 {
        Some(n)
    } else {
        None
    }
}

/// ASCII-lowercased copy; byte offsets stay aligned with the original.
fn lower_ascii(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii() {
                b.to_ascii_lowercase() as char
            } else {
                '?'
            }
        })
        .collect()
}

/// Capture `[\d.,]+` after `"key"\s*:\s*"?` in `lower` (already
/// ASCII-lowercased, `key` given lowercased with quotes). Tries every
/// occurrence until one is followed by a number, like a regex search.
fn capture_json_number(lower: &str, key: &str) -> Option<String> {
    let bytes = lower.as_bytes();
    let mut from = 0;
    while let Some(rel) = lower[from..].find(key) {
        let mut i = from + rel + key.len();
        let skip_ws = |mut i: usize| {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            i
        };
        i = skip_ws(i);
        if i < bytes.len() && bytes[i] == b':' {
            i = skip_ws(i + 1);
            if i < bytes.len() && bytes[i] == b'"' {
                i += 1;
            }
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || matches!(bytes[i], b'.' | b',')) {
                i += 1;
            }
            if i > start {
                return Some(lower[start..i].to_string());
            }
        }
        from += rel + key.len();
    }
    None
}

/// The `"balance": N, "...point..."` / `"...reward..."` pattern: a bare
/// balance only counts when the following key mentions points/rewards.
fn capture_balance(lower: &str) -> Option<String> {
    let bytes = lower.as_bytes();
    let key = "\"balance\"";
    let mut from = 0;
    while let Some(rel) = lower[from..].find(key) {
        let mut i = from + rel + key.len();
        let skip_ws = |mut i: usize| {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            i
        };
        i = skip_ws(i);
        if i < bytes.len() && bytes[i] == b':' {
            i = skip_ws(i + 1);
            if i < bytes.len() && bytes[i] == b'"' {
                i += 1;
            }
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || matches!(bytes[i], b'.' | b',')) {
                i += 1;
            }
            if i > start {
                let raw = &lower[start..i];
                let trimmed = raw.trim_end_matches([',', '.']);
                i = start + trimmed.len();
                let value = trimmed.to_string();
                if i < bytes.len() && bytes[i] == b'"' {
                    i += 1;
                }
                i = skip_ws(i);
                if i < bytes.len() && bytes[i] == b',' {
                    i = skip_ws(i + 1);
                    if i < bytes.len() && bytes[i] == b'"' {
                        let rest = &lower[i + 1..];
                        let key_end = rest.find('"').unwrap_or(rest.len());
                        let next_key = &rest[..key_end];
                        if next_key.contains("point") || next_key.contains("reward") {
                            return Some(value);
                        }
                    }
                }
            }
        }
        from += rel + key.len();
    }
    None
}

fn capture_data_attr(lower: &str) -> Option<String> {
    let marker = "data-points-balance=\"";
    let start = lower.find(marker)? + marker.len();
    let rest = &lower[start..];
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .unwrap_or(rest.len());
    if end == 0 {
        None
    } else {
        Some(rest[..end].to_string())
    }
}

/// Read the points balance from rewards.bing.com HTML only when it appears
/// unambiguously in structured data (same patterns as rewards.js). When it
/// cannot be read reliably the fields stay `None` and the UI shows only
/// "sesión iniciada": nothing invented.
pub fn parse_points(html: &str) -> RewardsPoints {
    let lower = lower_ascii(html);
    let mut points = None;
    for capture in [
        capture_json_number(&lower, "\"pointsbalance\""),
        capture_json_number(&lower, "\"availablepoints\""),
        capture_balance(&lower),
        capture_data_attr(&lower),
    ] {
        if let Some(raw) = capture {
            points = to_points(&raw);
            if points.is_some() {
                break;
            }
        }
    }
    let daily_done = capture_json_number(&lower, "\"dailypointsearned\"")
        .or_else(|| capture_json_number(&lower, "\"pointsearnedtoday\""))
        .and_then(|raw| to_points(&raw));
    let daily_total = capture_json_number(&lower, "\"dailypointsgoal\"")
        .or_else(|| capture_json_number(&lower, "\"dailygoal\""))
        .and_then(|raw| to_points(&raw));
    RewardsPoints {
        points,
        daily_done,
        daily_total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_combines_setting_and_session() {
        // Cookies only travel with mode on AND signed in.
        assert_eq!(state(false, true), RewardsState::Off);
        assert_eq!(state(false, false), RewardsState::Off);
        assert_eq!(state(true, false), RewardsState::OnNoSession);
        assert_eq!(state(true, true), RewardsState::SignedIn);
    }

    #[test]
    fn auth_cookie_names_are_the_real_ones() {
        assert!(is_auth_cookie_name("_U"));
        assert!(is_auth_cookie_name("_C_Auth"));
        assert!(is_auth_cookie_name("RPSSecAuth"));
        assert!(is_auth_cookie_name("RPSAuth"));
        // MUID exists anonymously too: not a session.
        assert!(!is_auth_cookie_name("MUID"));
        assert!(!is_auth_cookie_name("_u"));
        assert!(!is_auth_cookie_name(""));
    }

    #[test]
    fn points_parser_reads_structured_data_and_never_invents() {
        assert_eq!(
            parse_points(
                r#"{"pointsBalance": 6500, "dailyPointsEarned": 30, "dailyPointsGoal": 60}"#
            ),
            RewardsPoints {
                points: Some(6500),
                daily_done: Some(30),
                daily_total: Some(60),
            }
        );
        assert_eq!(
            parse_points(r#"{"availablePoints":"1,234"}"#).points,
            Some(1234)
        );
        assert_eq!(
            parse_points("<html>sin datos de puntos</html>"),
            RewardsPoints::default()
        );
        assert_eq!(parse_points("").points, None);
    }

    #[test]
    fn points_parser_extra_patterns() {
        assert_eq!(
            parse_points(r#"<div data-points-balance="2.500"></div>"#).points,
            Some(2500)
        );
        assert_eq!(
            parse_points(r#"{"balance": 900, "pointsLabel": "puntos"}"#).points,
            Some(900)
        );
        // A bare balance with no points/rewards context does not count.
        assert_eq!(parse_points(r#"{"balance": 900, "currency": "USD"}"#).points, None);
        // Alternate daily keys.
        let p = parse_points(r#"{"pointsEarnedToday": 12, "dailyGoal": 90}"#);
        assert_eq!(p.daily_done, Some(12));
        assert_eq!(p.daily_total, Some(90));
        // Implausible balances are rejected, not shown.
        assert_eq!(
            parse_points(r#"{"pointsBalance": 99999999}"#).points,
            None
        );
    }
}
