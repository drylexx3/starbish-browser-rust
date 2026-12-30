//! Motor de búsqueda Starbish: la página de resultados es interna y Bing
//! solo actúa como motor por detrás. Se pide el HTML a Bing y aquí se
//! parsea. Sin API key: si Bing bloquea o cambia su HTML, el parser
//! devuelve cero resultados y la página lo dice, sin inventar nada.
//!
//! Tipos: all | images | news | videos. Freshness: '' | day | week | month.
//! Freshness verificado en vivo (2026-12-29, UA Chrome, es):
//!   web:  qft=+filterui:age-lt1440 (día) / lt10080 (semana) / lt43200 (mes)
//!   news: qft=interval="7" (24 h) / "8" (7 días) / "9" (30 días),
//!         tal como enlaza el propio filtro de Bing Noticias.
//!         (filterui:age en /news/search NO filtra: se comprobó en vivo.)
//!
//! Puerto fiel de `starbish-browser/src/lib/search.js` (parsers probados
//! contra fixtures reales de Bing), con DOM real (scraper) en vez de regex.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use scraper::{ElementRef, Html, Selector};

pub const BING_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
    (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

const CACHE_TTL: Duration = Duration::from_secs(5 * 60);
const CACHE_MAX: usize = 50;
const FETCH_TIMEOUT: Duration = Duration::from_secs(12);
const SUGGEST_TIMEOUT: Duration = Duration::from_millis(2500);
const RETRY_DELAYS_MS: [u64; 2] = [400, 1200];

// ---------------------------------------------------------------------------
// Tipos públicos
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SearchKind {
    #[default]
    All,
    Images,
    News,
    Videos,
}

impl SearchKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            SearchKind::All => "all",
            SearchKind::Images => "images",
            SearchKind::News => "news",
            SearchKind::Videos => "videos",
        }
    }

    /// Valores desconocidos caen a `All`, como `normalizeType` en search.js.
    pub fn from_str(s: &str) -> SearchKind {
        match s {
            "images" => SearchKind::Images,
            "news" => SearchKind::News,
            "videos" => SearchKind::Videos,
            _ => SearchKind::All,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchResult {
    pub title: String,
    pub url: String,
    pub domain: String,
    pub display: String,
    pub snippet: String,
    pub date: String,
    /// (título, url) de sitelinks / deep links, máx. 6.
    pub sitelinks: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImageResult {
    pub title: String,
    pub desc: String,
    pub source_url: String,
    pub image_url: String,
    pub thumb: String,
    pub domain: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewsResult {
    pub title: String,
    pub url: String,
    pub source: String,
    pub domain: String,
    pub snippet: String,
    pub date: String,
    pub thumb: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct VideoResult {
    pub title: String,
    pub url: String,
    pub domain: String,
    pub thumb: String,
    pub duration: String,
    pub views: String,
    pub date: String,
    pub source: String,
    pub channel: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Featured {
    pub title: String,
    pub text: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SearchPage {
    pub kind: SearchKind,
    pub results: Vec<SearchResult>,
    pub images: Vec<ImageResult>,
    pub news: Vec<NewsResult>,
    pub videos: Vec<VideoResult>,
    pub count: String,
    pub featured: Option<Featured>,
    pub related: Vec<String>,
    pub did_you_mean: String,
    pub from_cache: bool,
}

impl SearchPage {
    pub fn total(&self) -> usize {
        self.results.len() + self.images.len() + self.news.len() + self.videos.len()
    }
}

fn empty_page(kind: SearchKind) -> SearchPage {
    SearchPage {
        kind,
        results: Vec::new(),
        images: Vec::new(),
        news: Vec::new(),
        videos: Vec::new(),
        count: String::new(),
        featured: None,
        related: Vec::new(),
        did_you_mean: String::new(),
        from_cache: false,
    }
}

// ---------------------------------------------------------------------------
// URLs de Bing
// ---------------------------------------------------------------------------

fn normalize_freshness(freshness: &str) -> &'static str {
    match freshness {
        "day" => "day",
        "week" => "week",
        "month" => "month",
        _ => "",
    }
}

fn clamp_page(page: u32) -> u32 {
    page.clamp(1, 20)
}

/// Misma semántica que `bingSearchUrl` en search.js: setlang=es, imágenes
/// por async con first=(page-1)*35 y count=35, noticias con interval,
/// web con filterui:age. Videos ignora freshness.
pub fn bing_search_url(query: &str, page: u32, kind: SearchKind, freshness: &str) -> String {
    let page = clamp_page(page);
    let freshness = normalize_freshness(freshness);
    let mut params = url::form_urlencoded::Serializer::new(String::new());
    params.append_pair("q", query);
    params.append_pair("setlang", "es");

    match kind {
        SearchKind::Images => {
            params.append_pair("first", &((page - 1) * 35).to_string());
            params.append_pair("count", "35");
            format!("https://www.bing.com/images/async?{}", params.finish())
        }
        SearchKind::News => {
            if page > 1 {
                params.append_pair("first", &((page - 1) * 10 + 1).to_string());
            }
            let interval = match freshness {
                "day" => Some("7"),
                "week" => Some("8"),
                "month" => Some("9"),
                _ => None,
            };
            if let Some(interval) = interval {
                params.append_pair("qft", &format!("interval=\"{interval}\""));
            }
            format!("https://www.bing.com/news/search?{}", params.finish())
        }
        SearchKind::Videos => {
            if page > 1 {
                params.append_pair("first", &((page - 1) * 10 + 1).to_string());
            }
            format!("https://www.bing.com/videos/search?{}", params.finish())
        }
        SearchKind::All => {
            if page > 1 {
                params.append_pair("first", &((page - 1) * 10 + 1).to_string());
            }
            let age = match freshness {
                "day" => Some("lt1440"),
                "week" => Some("lt10080"),
                "month" => Some("lt43200"),
                _ => None,
            };
            if let Some(age) = age {
                params.append_pair("qft", &format!("+filterui:age-{age}"));
            }
            format!("https://www.bing.com/search?{}", params.finish())
        }
    }
}

/// Equivalente a `encodeURIComponent` de JS.
const ENCODE_URI_COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

pub fn bing_suggest_url(query: &str) -> String {
    format!(
        "https://api.bing.com/qsonhs.aspx?q={}",
        utf8_percent_encode(query, ENCODE_URI_COMPONENT)
    )
}

// ---------------------------------------------------------------------------
// Utilidades de texto / URL
// ---------------------------------------------------------------------------

/// Decodifica entidades HTML comunes y numéricas, como `decodeEntities`
/// en search.js. Las desconocidas quedan tal cual.
fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(idx) = rest.find('&') {
        out.push_str(&rest[..idx]);
        let tail = &rest[idx..];
        let Some(semi) = tail.find(';').filter(|&s| s <= 12) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..semi];
        let decoded: Option<String> = if let Some(hex) = entity
            .strip_prefix("#x")
            .or_else(|| entity.strip_prefix("#X"))
        {
            u32::from_str_radix(hex, 16)
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string())
        } else if let Some(dec) = entity.strip_prefix('#') {
            dec.parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string())
        } else {
            named_entity(entity).map(|s| s.to_string())
        };
        match decoded {
            Some(s) => {
                out.push_str(&s);
                rest = &tail[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn named_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        "aacute" => "á",
        "eacute" => "é",
        "iacute" => "í",
        "oacute" => "ó",
        "uacute" => "ú",
        "Aacute" => "Á",
        "Eacute" => "É",
        "Iacute" => "Í",
        "Oacute" => "Ó",
        "Uacute" => "Ú",
        "ntilde" => "ñ",
        "Ntilde" => "Ñ",
        "uuml" => "ü",
        "iexcl" => "¡",
        "iquest" => "¿",
        "hellip" => "…",
        "mdash" => "—",
        "ndash" => "–",
        "rsquo" => "’",
        "lsquo" => "‘",
        "rdquo" => "”",
        "ldquo" => "“",
        "middot" => "·",
        _ => return None,
    })
}

/// Como `stripTags` en search.js, sobre texto ya sin etiquetas:
/// decodifica entidades y colapsa espacios.
fn clean_text(text: &str) -> String {
    decode_entities(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Texto visible de un elemento, con nodos separados por espacio
/// (equivalente a reemplazar etiquetas por espacio y colapsar).
fn text_of(el: ElementRef<'_>) -> String {
    let joined = el.text().collect::<Vec<_>>().join(" ");
    clean_text(&joined)
}

fn attr(el: ElementRef<'_>, name: &str) -> String {
    el.value().attr(name).unwrap_or("").to_string()
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("selector estático válido")
}

fn first<'a>(el: ElementRef<'a>, selector: &str) -> Option<ElementRef<'a>> {
    el.select(&sel(selector)).next()
}

fn domain_of(url: &str) -> String {
    match url::Url::parse(url) {
        Ok(u) => u
            .host_str()
            .unwrap_or("")
            .strip_prefix("www.")
            .unwrap_or_else(|| u.host_str().unwrap_or(""))
            .to_string(),
        Err(_) => String::new(),
    }
}

fn is_bing_host(host: &str) -> bool {
    host == "bing.com" || host.ends_with(".bing.com")
}

fn is_bing_url(url: &str) -> bool {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| is_bing_host(&h.to_ascii_lowercase())))
        .unwrap_or(false)
}

fn is_http_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn absolute_https(url: &str) -> String {
    let raw = decode_entities(url);
    let raw = raw.trim();
    if let Some(rest) = raw.strip_prefix("//") {
        format!("https://{rest}")
    } else {
        raw.to_string()
    }
}

/// Bing envuelve los enlaces en /ck/a?...&u=a1<base64url del destino>.
/// Decodificamos pa' enlazar directo al sitio, sin pasar por Bing.
/// - Enlace directo a otro sitio: se devuelve tal cual.
/// - Vertical interno de Bing (/images, /videos…) o sin destino: `None`.
pub fn decode_bing_redirect(href: &str) -> Option<String> {
    let raw = decode_entities(href);
    let base = url::Url::parse("https://www.bing.com").ok()?;
    let parsed = base.join(&raw).ok()?;
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    if !is_bing_host(&host) {
        return Some(raw);
    }
    let param = parsed
        .query_pairs()
        .find(|(k, _)| k == "u")
        .map(|(_, v)| v.into_owned())?;
    let b64 = param.strip_prefix("a1")?;
    let decoded = URL_SAFE_NO_PAD.decode(b64.trim_end_matches('=')).ok()?;
    let decoded = String::from_utf8(decoded).ok()?;
    if is_http_url(&decoded) {
        Some(decoded)
    } else {
        None // verticales internos de Bing (/images, /videos…)
    }
}

// ---------------------------------------------------------------------------
// Fecha al inicio del snippet
// ---------------------------------------------------------------------------

/// Equivalente al regex DATE_PREFIX de search.js:
/// "28 dic 2026 · …", "Hace 3 horas · …", "4 days ago · …", "28/12/2026 - …".
/// Devuelve (fecha, índice en bytes donde empieza el resto).
fn parse_date_prefix(snippet: &str) -> Option<(String, usize)> {
    let chars: Vec<char> = snippet.chars().collect();
    let offsets: Vec<usize> = snippet
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(snippet.len()))
        .collect();
    let (date_end, rest) = date_prefix_chars(&chars)?;
    let date: String = chars[..date_end].iter().collect::<String>().trim().to_string();
    if date.is_empty() {
        return None;
    }
    Some((date, offsets[rest.min(chars.len())]))
}

fn is_sep(c: char) -> bool {
    matches!(c, '·' | '-' | '—')
}

fn skip_spaces(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    i
}

/// Tras la fecha (que termina en `end`) debe venir `\s*[·\-—]\s*`.
/// Devuelve (fin de la fecha sin espacios, inicio del resto).
fn expect_sep(chars: &[char], end: usize) -> Option<(usize, usize)> {
    let i = skip_spaces(chars, end);
    if i < chars.len() && is_sep(chars[i]) {
        Some((end, skip_spaces(chars, i + 1)))
    } else {
        None
    }
}

fn word_at(chars: &[char], i: usize, word: &str) -> Option<usize> {
    let w: Vec<char> = word.chars().collect();
    if i + w.len() > chars.len() {
        return None;
    }
    for (k, wc) in w.iter().enumerate() {
        if !chars[i + k].eq_ignore_ascii_case(wc) {
            return None;
        }
    }
    Some(i + w.len())
}

fn digits(chars: &[char], mut i: usize, max: usize) -> Option<(usize, usize)> {
    let start = i;
    while i < chars.len() && chars[i].is_ascii_digit() && i - start < max {
        i += 1;
    }
    if i == start {
        None
    } else {
        Some((start, i))
    }
}

/// Lee una palabra de letras; devuelve (inicio, fin).
fn letters(chars: &[char], mut i: usize) -> Option<(usize, usize)> {
    let start = i;
    while i < chars.len() && chars[i].is_alphabetic() {
        i += 1;
    }
    if i == start {
        None
    } else {
        Some((start, i))
    }
}

fn date_prefix_chars(chars: &[char]) -> Option<(usize, usize)> {
    let start = skip_spaces(chars, 0);

    // "hace <2..30 chars sin separador> · …"
    if let Some(after) = word_at(chars, start, "hace") {
        if after < chars.len() && chars[after].is_whitespace() {
            let content = skip_spaces(chars, after);
            let mut k = content;
            while k < chars.len() && !is_sep(chars[k]) {
                k += 1;
                let trimmed_len = chars[content..k]
                    .iter()
                    .collect::<String>()
                    .trim_end()
                    .chars()
                    .count();
                if (2..=30).contains(&trimmed_len)
                    && k < chars.len()
                    && is_sep(chars[k])
                {
                    let date_end = content
                        + chars[content..k]
                            .iter()
                            .collect::<String>()
                            .trim_end()
                            .chars()
                            .count();
                    return Some((date_end, skip_spaces(chars, k + 1)));
                }
                if trimmed_len > 30 {
                    break;
                }
            }
        }
    }

    // "<n> minutes|hours|days|weeks|months|years ago · …"
    if let Some((_, after_num)) = digits(chars, start, usize::MAX) {
        let i = skip_spaces(chars, after_num);
        if i > after_num {
            if let Some((us, ue)) = letters(chars, i) {
                let unit: String = chars[us..ue].iter().collect::<String>().to_lowercase();
                if matches!(
                    unit.as_str(),
                    "minute" | "minutes" | "hour" | "hours" | "day" | "days" | "week"
                        | "weeks" | "month" | "months" | "year" | "years"
                ) {
                    let j = skip_spaces(chars, ue);
                    if j > ue {
                        if let Some(after_ago) = word_at(chars, j, "ago") {
                            if let Some(found) = expect_sep(chars, after_ago) {
                                return Some(found);
                            }
                        }
                    }
                }
            }
        }
    }

    // "<d> [de] <mes…>[.] [de] <yyyy> · …"
    if let Some((ds, de)) = digits(chars, start, 2) {
        let _ = ds;
        // El día es de 1-2 dígitos: si sigue otro dígito, no es esta forma.
        if de >= chars.len() || !chars[de].is_ascii_digit() {
            let mut i = skip_spaces(chars, de);
            if i > de {
                if let Some(after_de) = word_at(chars, i, "de") {
                    let j = skip_spaces(chars, after_de);
                    if j > after_de {
                        i = j;
                    }
                }
                if let Some((ms, me)) = letters(chars, i) {
                    let month: String =
                        chars[ms..me].iter().collect::<String>().to_lowercase();
                    const MONTHS: [&str; 13] = [
                        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep",
                        "sept", "oct", "nov", "dic",
                    ];
                    if MONTHS.iter().any(|m| month.starts_with(m)) {
                        let mut j = me;
                        if j < chars.len() && chars[j] == '.' {
                            j += 1;
                        }
                        let k = skip_spaces(chars, j);
                        if k > j {
                            let mut y = k;
                            if let Some(after_de) = word_at(chars, y, "de") {
                                let m = skip_spaces(chars, after_de);
                                if m > after_de {
                                    y = m;
                                }
                            }
                            if let Some((ys, ye)) = digits(chars, y, 4) {
                                if ye - ys == 4
                                    && (ye >= chars.len() || !chars[ye].is_ascii_digit())
                                {
                                    if let Some(found) = expect_sep(chars, ye) {
                                        return Some(found);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // "<d>/<m>/<yyyy> · …"
    if let Some((_, de)) = digits(chars, start, 2) {
        if de < chars.len() && chars[de] == '/' {
            if let Some((_, me)) = digits(chars, de + 1, 2) {
                if me < chars.len() && chars[me] == '/' {
                    if let Some((ys, ye)) = digits(chars, me + 1, 4) {
                        if ye - ys == 4 {
                            if let Some(found) = expect_sep(chars, ye) {
                                return Some(found);
                            }
                        }
                    }
                }
            }
        }
    }

    None
}

/// Si el snippet empieza por la fecha ya extraída del DOM, la quita
/// junto con el separador que la sigue.
fn strip_date_prefix_text(snippet: &str, date: &str) -> String {
    let date_chars = date.chars().count();
    let head: String = snippet.chars().take(date_chars).collect();
    if head.to_lowercase() != date.to_lowercase() {
        return snippet.to_string();
    }
    let rest: String = snippet.chars().skip(date_chars).collect();
    let rest = rest.trim_start();
    let rest = match rest.chars().next() {
        Some(c) if is_sep(c) => rest[c.len_utf8()..].trim_start(),
        _ => rest,
    };
    rest.trim().to_string()
}

// ---------------------------------------------------------------------------
// Parsers
// ---------------------------------------------------------------------------

pub fn parse_web(html: &str) -> SearchPage {
    let doc = Html::parse_document(html);
    let mut page = empty_page(SearchKind::All);
    let mut seen: HashSet<String> = HashSet::new();

    for block in doc.select(&sel("li.b_algo")) {
        let Some(link) = first(block, "h2 a") else {
            continue;
        };
        let Some(url) = decode_bing_redirect(&attr(link, "href")) else {
            continue;
        };
        if seen.contains(&url) {
            continue;
        }
        let title = text_of(link);
        if title.is_empty() {
            continue;
        }
        let mut snippet = first(block, "p").map(text_of).unwrap_or_default();
        let display = first(block, "cite")
            .map(text_of)
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| domain_of(&url));

        let mut date = first(block, ".news_dt, .b_dt")
            .map(text_of)
            .unwrap_or_default();
        if !date.is_empty() {
            snippet = strip_date_prefix_text(&snippet, &date);
        }
        if let Some((found, rest_idx)) = parse_date_prefix(&snippet) {
            if date.is_empty() {
                date = found;
            }
            snippet = snippet[rest_idx..].trim().to_string();
        }

        // Sitelinks / deep links: enlaces extra únicos dentro del bloque.
        let mut sitelinks: Vec<(String, String)> = Vec::new();
        let mut seen_links: HashSet<String> = HashSet::from([url.clone()]);
        for a in block.select(&sel("a")) {
            if sitelinks.len() >= 6 {
                break;
            }
            let Some(href) = decode_bing_redirect(&attr(a, "href")) else {
                continue;
            };
            if seen_links.contains(&href) || is_bing_url(&href) {
                continue;
            }
            let text = text_of(a);
            let len = text.chars().count();
            if !(2..=80).contains(&len) || text == title || text.contains("http") {
                continue;
            }
            seen_links.insert(href.clone());
            sitelinks.push((text, href));
        }

        seen.insert(url.clone());
        page.results.push(SearchResult {
            title,
            domain: domain_of(&url),
            url,
            display,
            snippet,
            date,
            sitelinks,
        });
    }

    page.count = doc
        .select(&sel(".sb_count"))
        .next()
        .map(text_of)
        .unwrap_or_default();

    // Destacado (respuesta/entidad) si Bing lo trae en un b_ans.
    if let Some(ans) = doc.select(&sel(".b_ans")).next() {
        let text = text_of(ans);
        if text.chars().count() > 30 {
            let title = first(ans, "h2").map(text_of).unwrap_or_default();
            let url = first(ans, "a")
                .and_then(|a| decode_bing_redirect(&attr(a, "href")))
                .filter(|u| !is_bing_url(u))
                .unwrap_or_default();
            page.featured = Some(Featured {
                title,
                text: text.chars().take(600).collect(),
                url,
            });
        }
    }

    // "Quisiste decir": bloque sp_requery o patrones de texto reales.
    let mut did_you_mean = String::new();
    if let Some(rq) = doc.select(&sel(".sp_requery")).next() {
        if let Some(a) = first(rq, "a") {
            did_you_mean = text_of(a);
            if did_you_mean.is_empty() {
                let href = decode_entities(&attr(a, "href"));
                if let Ok(base) = url::Url::parse("https://www.bing.com") {
                    if let Ok(parsed) = base.join(&href) {
                        did_you_mean = parsed
                            .query_pairs()
                            .find(|(k, _)| k == "q")
                            .map(|(_, v)| v.into_owned())
                            .unwrap_or_default();
                    }
                }
            }
        }
    }
    if did_you_mean.is_empty() {
        did_you_mean = did_you_mean_from_text(html);
    }
    page.did_you_mean = did_you_mean;

    if let Some(rs) = doc.select(&sel(".b_rs")).next() {
        for a in rs.select(&sel("a")) {
            if page.related.len() >= 8 {
                break;
            }
            let text = text_of(a);
            if text.chars().count() > 2 && !page.related.contains(&text) {
                page.related.push(text);
            }
        }
    }

    page
}

/// Fallback de "Quisiste decir": busca las frases reales en el HTML y
/// toma el texto del primer enlace que las sigue.
fn did_you_mean_from_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    for phrase in ["quisiste decir", "mostrando resultados para", "did you mean"] {
        let Some(pos) = lower.find(phrase) else {
            continue;
        };
        let tail = &html[pos + phrase.len()..];
        // Solo vale si el enlace viene pegado a la frase ([:\s]*<a…>).
        let trimmed = tail.trim_start_matches([':', ' ', '\t', '\n', '\r']);
        if tail.len() - trimmed.len() > 4 || !trimmed.to_ascii_lowercase().starts_with("<a") {
            continue;
        }
        let Some(open_end) = trimmed.find('>') else {
            continue;
        };
        let inner = &trimmed[open_end + 1..];
        let Some(close) = inner.to_ascii_lowercase().find("</a>") else {
            continue;
        };
        let frag = Html::parse_fragment(&inner[..close]);
        let text = clean_text(&frag.root_element().text().collect::<Vec<_>>().join(" "));
        if !text.is_empty() {
            return text;
        }
    }
    String::new()
}

pub fn parse_images(html: &str) -> SearchPage {
    let doc = Html::parse_document(html);
    let mut page = empty_page(SearchKind::Images);
    let mut seen: HashSet<String> = HashSet::new();

    for a in doc.select(&sel("a.iusc")) {
        if page.images.len() >= 60 {
            break;
        }
        let Ok(data) = serde_json::from_str::<serde_json::Value>(&attr(a, "m")) else {
            continue;
        };
        let get = |key: &str| data.get(key).and_then(|v| v.as_str()).unwrap_or("");
        let source_url = absolute_https(get("purl"));
        let image_url = absolute_https(get("murl"));
        let thumb = absolute_https(get("turl"));
        if !is_http_url(&source_url) || is_bing_url(&source_url) {
            continue;
        }
        if !is_http_url(&image_url) || seen.contains(&image_url) {
            continue;
        }
        seen.insert(image_url.clone());
        let title_raw = if get("t").is_empty() { get("desc") } else { get("t") };
        page.images.push(ImageResult {
            title: clean_text(title_raw),
            desc: clean_text(get("desc")),
            domain: domain_of(&source_url),
            source_url,
            thumb: if is_http_url(&thumb) { thumb } else { image_url.clone() },
            image_url,
        });
    }
    page
}

pub fn parse_news(html: &str) -> SearchPage {
    let doc = Html::parse_document(html);
    let mut page = empty_page(SearchKind::News);
    let mut seen: HashSet<String> = HashSet::new();

    for card in doc.select(&sel(".news-card")) {
        if page.news.len() >= 30 {
            break;
        }
        let url_raw = {
            let u = attr(card, "data-url");
            if u.is_empty() {
                attr(card, "url")
            } else {
                u
            }
        };
        let url = absolute_https(&url_raw);
        if !is_http_url(&url) || is_bing_url(&url) || seen.contains(&url) {
            continue;
        }
        let title_raw = {
            let t = attr(card, "data-title");
            if t.is_empty() {
                attr(card, "title")
            } else {
                t
            }
        };
        let title = clean_text(&title_raw);
        if title.is_empty() {
            continue;
        }
        let author = clean_text(&attr(card, "data-author"));
        let snippet = first(card, ".snippet")
            .map(|el| {
                let t = attr(el, "title");
                if t.is_empty() {
                    text_of(el)
                } else {
                    clean_text(&t)
                }
            })
            .unwrap_or_default();
        // Fecha relativa: primer span con aria-label (la fecha absoluta).
        // Con DOM sale también cuando va envuelta en un div (ns_sc_tm),
        // caso que el regex de search.js perdía.
        let date = card
            .select(&sel("span[aria-label]"))
            .next()
            .map(text_of)
            .unwrap_or_default();
        let thumb = card
            .select(&sel("[data-src-hq]"))
            .next()
            .map(|el| attr(el, "data-src-hq"))
            .filter(|t| !t.is_empty())
            .or_else(|| {
                card.select(&sel("img[src]"))
                    .map(|el| attr(el, "src"))
                    .find(|src| is_http_url(src))
            })
            .map(|t| absolute_https(&t))
            .unwrap_or_default();

        seen.insert(url.clone());
        page.news.push(NewsResult {
            title,
            domain: domain_of(&url),
            source: if author.is_empty() {
                domain_of(&url)
            } else {
                author
            },
            url,
            snippet,
            date,
            thumb,
        });
    }
    page
}

pub fn parse_videos(html: &str) -> SearchPage {
    let doc = Html::parse_document(html);
    let mut page = empty_page(SearchKind::Videos);
    let mut seen: HashSet<String> = HashSet::new();

    // Tarjeta real actual: <a class="mc_vtvc_link"><div class="mc_vtvc_con_rc"
    // ourl="…">…<div class="vrhdata" vrhm="{json murl/vt/du}">. Se acepta
    // también el formato viejo con mmeta="{json murl/turl}" en el contenedor
    // .mc_vtvc (que envuelve al enlace; el dedup por URL evita duplicar).
    for card in doc.select(&sel("a.mc_vtvc_link, .mc_vtvc")) {
        if page.videos.len() >= 40 {
            break;
        }
        let meta_raw = card
            .select(&sel("[vrhm]"))
            .next()
            .map(|el| attr(el, "vrhm"))
            .filter(|m| !m.is_empty())
            .or_else(|| {
                let own = attr(card, "mmeta");
                if own.is_empty() {
                    card.select(&sel("[mmeta]"))
                        .next()
                        .map(|el| attr(el, "mmeta"))
                } else {
                    Some(own)
                }
            })
            .unwrap_or_default();
        let meta: serde_json::Value =
            serde_json::from_str(&meta_raw).unwrap_or(serde_json::Value::Null);
        let mget = |key: &str| meta.get(key).and_then(|v| v.as_str()).unwrap_or("");

        let ourl = {
            let own = attr(card, "ourl");
            if own.is_empty() {
                card.select(&sel("[ourl]"))
                    .next()
                    .map(|el| attr(el, "ourl"))
                    .unwrap_or_default()
            } else {
                own
            }
        };
        let url = absolute_https(if mget("murl").is_empty() {
            &ourl
        } else {
            mget("murl")
        });
        if !is_http_url(&url) || is_bing_url(&url) || seen.contains(&url) {
            continue;
        }

        let title = {
            let from_meta = clean_text(mget("vt"));
            if !from_meta.is_empty() {
                from_meta
            } else if let Some(el) = first(card, ".mc_vtvc_title") {
                let t = attr(el, "title");
                if t.is_empty() {
                    text_of(el)
                } else {
                    clean_text(&t)
                }
            } else {
                String::new()
            }
        };
        if title.is_empty() {
            continue;
        }

        let duration = first(card, ".mc_bc_rc.items")
            .map(text_of)
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| clean_text(mget("du")));
        let views = first(card, ".meta_vc_content")
            .map(text_of)
            .unwrap_or_default();
        let date = first(card, ".meta_pd_content")
            .map(text_of)
            .unwrap_or_default();

        let rows: Vec<Vec<String>> = card
            .select(&sel(".mc_vtvc_meta_row"))
            .map(|row| {
                row.select(&sel("span"))
                    .map(text_of)
                    .filter(|t| !t.is_empty())
                    .collect()
            })
            .collect();
        let source_row: &[String] = rows
            .iter()
            .find(|r| {
                !r.is_empty() && {
                    let joined = r.join(" ").to_lowercase();
                    !joined.contains("visualizaciones") && !joined.contains("views")
                }
            })
            .map(|r| r.as_slice())
            .unwrap_or(&[]);

        let thumb_raw = if !mget("turl").is_empty() {
            mget("turl").to_string()
        } else {
            card.select(&sel("[data-src]"))
                .map(|el| attr(el, "data-src"))
                .find(|src| is_http_url(src))
                .or_else(|| {
                    card.select(&sel("img[src]"))
                        .map(|el| attr(el, "src"))
                        .find(|src| is_http_url(src))
                })
                .unwrap_or_default()
        };

        seen.insert(url.clone());
        page.videos.push(VideoResult {
            title,
            domain: domain_of(&url),
            thumb: absolute_https(&thumb_raw),
            duration,
            views,
            date,
            source: source_row
                .first()
                .cloned()
                .unwrap_or_else(|| domain_of(&url)),
            channel: source_row.get(1).cloned().unwrap_or_default(),
            url,
        });
    }
    page
}

pub fn parse_suggestions(json: &str) -> Vec<String> {
    let Ok(data) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    if let Some(groups) = data
        .get("AS")
        .and_then(|a| a.get("Results"))
        .and_then(|r| r.as_array())
    {
        for group in groups {
            if let Some(suggests) = group.get("Suggests").and_then(|s| s.as_array()) {
                for s in suggests {
                    if let Some(txt) = s.get("Txt").and_then(|t| t.as_str()) {
                        if !out.iter().any(|o| o == txt) {
                            out.push(txt.to_string());
                        }
                    }
                }
            }
        }
    }
    out.truncate(8);
    out
}

// ---------------------------------------------------------------------------
// Resaltado sin acentos
// ---------------------------------------------------------------------------

/// Pliega un carácter: minúscula y sin acento (como normalize('NFD') +
/// quitar diacríticos en search.js; ñ -> n). `None` = marca combinante
/// suelta, se descarta.
fn fold_char(c: char) -> Option<char> {
    if ('\u{0300}'..='\u{036f}').contains(&c) {
        return None;
    }
    let lower = c.to_lowercase().next().unwrap_or(c);
    Some(match lower {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'ď' | 'đ' | 'ð' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'õ' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ś' | 'š' | 'ş' => 's',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    })
}

/// Parte el texto en (fragmento, es_match) según términos de la consulta,
/// sin acentos ni mayúsculas. La UI pinta los `true` como resaltado.
/// Los fragmentos concatenados reproducen el texto original exacto.
pub fn highlight_parts(query: &str, text: &str) -> Vec<(String, bool)> {
    if text.is_empty() {
        return Vec::new();
    }
    // Términos plegados, únicos, de 2+ caracteres, del más largo al corto
    // (como la alternancia del regex en search.js).
    let folded_query: String = query.chars().filter_map(fold_char).collect();
    let mut terms: Vec<Vec<char>> = Vec::new();
    for term in folded_query.split(|c: char| !(c.is_ascii_alphanumeric())) {
        if term.chars().count() >= 2 {
            let t: Vec<char> = term.chars().collect();
            if !terms.contains(&t) {
                terms.push(t);
            }
        }
    }
    terms.sort_by_key(|t| std::cmp::Reverse(t.len()));
    if terms.is_empty() {
        return vec![(text.to_string(), false)];
    }

    // Texto plegado carácter a carácter, recordando el rango en bytes
    // del carácter original pa' recortar sin desalinear acentos.
    let mut folded: Vec<char> = Vec::new();
    let mut ranges: Vec<(usize, usize)> = Vec::new(); // (inicio, fin) en bytes
    for (i, c) in text.char_indices() {
        match fold_char(c) {
            Some(f) => {
                folded.push(f);
                ranges.push((i, i + c.len_utf8()));
            }
            // Marca combinante suelta: se pega al carácter anterior pa'
            // que los fragmentos concatenados reproduzcan el original.
            None => {
                if let Some(last) = ranges.last_mut() {
                    last.1 = i + c.len_utf8();
                }
            }
        }
    }

    let mut parts: Vec<(String, bool)> = Vec::new();
    let mut last = 0usize; // índice en `folded` ya emitido
    let mut i = 0usize;
    while i < folded.len() {
        let matched = terms
            .iter()
            .find(|t| folded[i..].starts_with(t.as_slice()))
            .map(|t| t.len());
        match matched {
            Some(len) => {
                if i > last {
                    parts.push((text[ranges[last].0..ranges[i - 1].1].to_string(), false));
                }
                parts.push((text[ranges[i].0..ranges[i + len - 1].1].to_string(), true));
                i += len;
                last = i;
            }
            None => i += 1,
        }
    }
    if last < folded.len() {
        parts.push((
            text[ranges[last].0..ranges[folded.len() - 1].1].to_string(),
            false,
        ));
    }
    if parts.is_empty() {
        vec![(text.to_string(), false)]
    } else {
        parts
    }
}

// ---------------------------------------------------------------------------
// Fetch con timeout, reintentos y caché de sesión en memoria
// ---------------------------------------------------------------------------

struct CacheEntry {
    at: Instant,
    page: SearchPage,
}

/// Motor de búsqueda con caché de sesión (TTL 5 min, máx. 50, LRU).
/// La caché separa anónimo de Rewards: un resultado cacheado sin sesión
/// no debe tapar una búsqueda que con Rewards sí acreditaría puntos,
/// ni al revés. Interior mutability (Mutex) porque `fetch` toma `&self`
/// y se llama desde un hilo trabajador.
pub struct SearchEngine {
    agent: ureq::Agent,
    suggest_agent: ureq::Agent,
    cache: Mutex<Vec<(String, CacheEntry)>>,
}

impl Default for SearchEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchEngine {
    pub fn new() -> Self {
        let make_agent = |timeout: Duration| -> ureq::Agent {
            let config = ureq::Agent::config_builder()
                .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
                .timeout_global(Some(timeout))
                .http_status_as_error(false)
                .build();
            config.into()
        };
        SearchEngine {
            agent: make_agent(FETCH_TIMEOUT),
            suggest_agent: make_agent(SUGGEST_TIMEOUT),
            cache: Mutex::new(Vec::new()),
        }
    }

    pub fn clear_cache(&self) {
        self.cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    fn cache_key(query: &str, page: u32, kind: SearchKind, freshness: &str, rewards: bool) -> String {
        format!(
            "{}|{}|{}|{}|{}",
            if rewards { "rewards" } else { "anon" },
            kind.as_str(),
            normalize_freshness(freshness),
            clamp_page(page),
            query.trim().to_lowercase()
        )
    }

    fn cache_get(&self, key: &str) -> Option<SearchPage> {
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let pos = cache.iter().position(|(k, _)| k == key)?;
        if cache[pos].1.at.elapsed() > CACHE_TTL {
            cache.remove(pos);
            return None;
        }
        // LRU simple: mover al final.
        let entry = cache.remove(pos);
        let mut page = entry.1.page.clone();
        page.from_cache = true;
        cache.push(entry);
        Some(page)
    }

    fn cache_set(&self, key: String, page: SearchPage) {
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.retain(|(k, _)| k != &key);
        cache.push((
            key,
            CacheEntry {
                at: Instant::now(),
                page,
            },
        ));
        while cache.len() > CACHE_MAX {
            cache.remove(0);
        }
    }

    fn get(
        &self,
        agent: &ureq::Agent,
        url: &str,
        cookie_header: Option<&str>,
    ) -> Result<(u16, String), String> {
        let mut req = agent
            .get(url)
            .header("User-Agent", BING_UA)
            .header("Accept-Language", "es-DO,es;q=0.9,en;q=0.7")
            .header("Accept", "text/html");
        // Solo con modo Rewards activo y sesión iniciada (lo decide la UI):
        // las cookies de Microsoft viajan pa' que los puntos se acrediten.
        // Sin cookie_header la petición es anónima, como siempre.
        if let Some(cookie) = cookie_header.filter(|c| !c.is_empty()) {
            req = req.header("Cookie", cookie);
        }
        let mut resp = req.call().map_err(|e| e.to_string())?;
        let status = resp.status().as_u16();
        let body = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| e.to_string())?;
        Ok((status, body))
    }

    /// Busca en Bing y devuelve la página parseada. Reintentos con
    /// backoff ante error de red, 5xx y 200 vacío (bloqueo suave),
    /// como search.js; los ceros nunca se cachean.
    pub fn fetch(
        &self,
        query: &str,
        page: u32,
        kind: SearchKind,
        freshness: &str,
        cookie_header: Option<&str>,
        rewards: bool,
    ) -> Result<SearchPage, String> {
        let key = Self::cache_key(query, page, kind, freshness, rewards);
        if let Some(cached) = self.cache_get(&key) {
            return Ok(cached);
        }

        let url = bing_search_url(query, page, kind, freshness);
        let mut last_error = String::new();
        // Mismo bucle que search.js: hasta 6 intentos si Bing devuelve
        // 200 vacío; error de red/5xx reintenta solo con los delays (3
        // intentos en total); 4xx no reintenta.
        for attempt in 0..=5usize {
            match self.get(&self.agent, &url, cookie_header) {
                Ok((status, _)) if !(200..300).contains(&status) => {
                    last_error = format!("Bing respondió {status}");
                    let retryable = status >= 500;
                    if !retryable || attempt >= RETRY_DELAYS_MS.len() {
                        return Err(last_error);
                    }
                    std::thread::sleep(Duration::from_millis(RETRY_DELAYS_MS[attempt]));
                }
                Ok((_, html)) => {
                    let data = match kind {
                        SearchKind::Images => parse_images(&html),
                        SearchKind::News => parse_news(&html),
                        SearchKind::Videos => parse_videos(&html),
                        SearchKind::All => parse_web(&html),
                    };
                    if data.total() == 0 && attempt < 5 {
                        // Bing a veces responde 200 con página vacía o
                        // bloqueo suave: reintenta.
                        let delay = RETRY_DELAYS_MS[attempt.min(RETRY_DELAYS_MS.len() - 1)]
                            + attempt as u64 * 500;
                        std::thread::sleep(Duration::from_millis(delay));
                        continue;
                    }
                    if data.total() > 0 {
                        self.cache_set(key, data.clone());
                    }
                    return Ok(data);
                }
                Err(err) => {
                    last_error = err;
                    if attempt >= RETRY_DELAYS_MS.len() {
                        return Err(last_error);
                    }
                    std::thread::sleep(Duration::from_millis(RETRY_DELAYS_MS[attempt]));
                }
            }
        }
        Err(last_error)
    }

    /// Sugerencias de Bing (qsonhs). Cualquier fallo devuelve vacío.
    pub fn suggestions(&self, query: &str, cookie_header: Option<&str>) -> Vec<String> {
        let q = query.trim();
        if q.chars().count() < 2 {
            return Vec::new();
        }
        match self.get(&self.suggest_agent, &bing_suggest_url(q), cookie_header) {
            Ok((status, body)) if (200..300).contains(&status) => parse_suggestions(&body),
            _ => Vec::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Tests (sin red; fixtures reales recortados de Bing, 2026-12-29)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const WEB: &str = include_str!("../tests/fixtures/bing-search.html");
    const IMAGES: &str = include_str!("../tests/fixtures/bing-images.html");
    const NEWS: &str = include_str!("../tests/fixtures/bing-news.html");
    const VIDEOS: &str = include_str!("../tests/fixtures/bing-videos.html");

    #[test]
    fn web_fixture_extracts_real_results() {
        let data = parse_web(WEB);
        assert!(data.results.len() >= 5, "results={}", data.results.len());
        assert!(data.count.contains("443,000"), "count={}", data.count);
        let first = &data.results[0];
        assert!(first.title.contains("Orca"), "title={}", first.title);
        assert_eq!(first.domain, "en.m.wikipedia.org");
        assert!(first.snippet.chars().count() > 20);
        assert_eq!(data.kind, SearchKind::All);
        assert_eq!(data.total(), data.results.len());
        assert!(!data.from_cache);
    }

    #[test]
    fn result_links_go_direct_never_through_bing() {
        let data = parse_web(WEB);
        for r in &data.results {
            assert!(r.url.starts_with("https://"), "{}", r.url);
            assert!(!r.url.contains("bing.com"), "{}", r.url);
            for (_, url) in &r.sitelinks {
                assert!(!url.contains("bing.com"), "{url}");
            }
        }
    }

    #[test]
    fn decode_redirect_unwraps_ck_a_and_rejects_verticals() {
        let wrapped =
            "https://www.bing.com/ck/a?!&&p=x&u=a1aHR0cHM6Ly9leGFtcGxlLmNvbS9vcmNh&ntb=1";
        assert_eq!(
            decode_bing_redirect(wrapped).as_deref(),
            Some("https://example.com/orca")
        );
        let vertical = "https://www.bing.com/ck/a?!&&u=a1L2ltYWdlcy9zZWFyY2g_cT1vcmNh";
        assert_eq!(decode_bing_redirect(vertical), None);
        assert_eq!(
            decode_bing_redirect("https://example.com/direct").as_deref(),
            Some("https://example.com/direct")
        );
        assert_eq!(decode_bing_redirect("/search?q=orca"), None);
    }

    #[test]
    fn blocked_html_yields_zero_nothing_invented() {
        let data = parse_web("<html><body>captcha</body></html>");
        assert_eq!(data.results.len(), 0);
        assert_eq!(data.featured, None);
        assert_eq!(data.did_you_mean, "");
    }

    #[test]
    fn sitelinks_date_featured_did_you_mean_related() {
        let html = r#"<ul>
          <li class="b_ans"><h2>Orca</h2><p>La orca es el delfín más grande del mundo y vive en todos los océanos del planeta.</p>
            <a href="https://example.com/orca">Fuente</a></li>
          <li class="b_algo"><h2><a href="https://example.com/orca">Orca — guía</a></h2>
            <cite>example.com</cite><p>28 dic 2026 · Todo sobre la orca y su hábitat natural.</p>
            <a href="https://example.com/orca/dieta">Dieta</a>
            <a href="https://example.com/orca/dieta">Dieta repetida</a>
            <a href="https://example.com/orca">Orca — guía</a></li>
          <li class="sp_requery"><h2>Quisiste decir: <a href="/search?q=orca+ballena">orca ballena</a></h2></li>
          <li class="b_rs"><ul><li><a href="/search?q=orca+en+cautiverio">orca en cautiverio</a></li>
            <li><a href="/search?q=ballena+asesina">ballena asesina</a></li></ul></li>
        </ul>"#;
        let data = parse_web(html);
        assert_eq!(data.results.len(), 1);
        assert_eq!(data.results[0].date, "28 dic 2026");
        assert!(!data.results[0].snippet.starts_with("28 dic"));
        assert_eq!(
            data.results[0].sitelinks,
            vec![(
                "Dieta".to_string(),
                "https://example.com/orca/dieta".to_string()
            )]
        );
        let featured = data.featured.expect("featured");
        assert_eq!(featured.title, "Orca");
        assert!(featured.text.contains("delfín más grande"));
        assert_eq!(featured.url, "https://example.com/orca");
        assert_eq!(data.did_you_mean, "orca ballena");
        assert_eq!(data.related, vec!["orca en cautiverio", "ballena asesina"]);
    }

    #[test]
    fn images_fixture_direct_source_links() {
        let data = parse_images(IMAGES);
        assert!(data.images.len() >= 2, "images={}", data.images.len());
        assert_eq!(data.kind, SearchKind::Images);
        for img in &data.images {
            assert!(img.title.chars().count() > 2);
            assert!(
                img.source_url.starts_with("https://")
                    && !img.source_url.contains("bing.com"),
                "{}",
                img.source_url
            );
            assert!(img.image_url.starts_with("https://"), "{}", img.image_url);
            assert!(img.thumb.starts_with("https://"), "{}", img.thumb);
            assert!(!img.domain.is_empty());
        }
    }

    #[test]
    fn news_fixture_real_cards() {
        let data = parse_news(NEWS);
        assert!(data.news.len() >= 2, "news={}", data.news.len());
        assert_eq!(data.kind, SearchKind::News);
        let first = &data.news[0];
        assert!(first.title.chars().count() > 5);
        assert!(
            first.url.starts_with("https://") && !first.url.contains("bing.com"),
            "{}",
            first.url
        );
        assert!(first.source.chars().count() > 1);
        assert!(first.snippet.chars().count() > 10);
        assert!(first.date.chars().count() > 1, "fecha relativa");
        assert!(
            first.thumb.starts_with("https://th.bing.com/"),
            "{}",
            first.thumb
        );
    }

    #[test]
    fn videos_fixture_real_cards() {
        let data = parse_videos(VIDEOS);
        assert!(data.videos.len() >= 2, "videos={}", data.videos.len());
        assert_eq!(data.kind, SearchKind::Videos);
        let first = &data.videos[0];
        assert!(first.title.chars().count() > 3);
        assert!(
            first.url.starts_with("https://") && !first.url.contains("bing.com"),
            "{}",
            first.url
        );
        // duration tipo "3:11"
        let mut it = first.duration.split(':');
        let (m, s) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
        assert!(
            !m.is_empty()
                && m.chars().all(|c| c.is_ascii_digit())
                && s.len() == 2
                && s.chars().all(|c| c.is_ascii_digit()),
            "duration={}",
            first.duration
        );
        assert!(first.source.chars().count() > 1);
        assert!(first.thumb.starts_with("https://"), "{}", first.thumb);
    }

    fn decoded(url: &str) -> String {
        percent_encoding::percent_decode_str(url)
            .decode_utf8_lossy()
            .into_owned()
    }

    #[test]
    fn url_building_type_and_freshness() {
        let p1 = bing_search_url("orca", 1, SearchKind::All, "");
        assert!(p1.contains("q=orca"), "{p1}");
        assert!(p1.contains("setlang=es"), "{p1}");
        assert!(!p1.contains("first="), "{p1}");
        assert!(bing_search_url("orca", 2, SearchKind::All, "").contains("first=11"));
        assert!(bing_search_url("orca", 3, SearchKind::All, "").contains("first=21"));
        // Freshness web verificado en vivo: qft=+filterui:age-lt…
        assert!(decoded(&bing_search_url("x", 1, SearchKind::All, "day"))
            .contains("qft=+filterui:age-lt1440"));
        assert!(decoded(&bing_search_url("x", 1, SearchKind::All, "week"))
            .contains("age-lt10080"));
        assert!(decoded(&bing_search_url("x", 1, SearchKind::All, "month"))
            .contains("age-lt43200"));
        // Imágenes: async con first=(page-1)*35 y count=35.
        let img = bing_search_url("orca", 3, SearchKind::Images, "");
        assert!(img.contains("bing.com/images/async?"), "{img}");
        assert!(img.contains("first=70"), "{img}");
        assert!(img.contains("count=35"), "{img}");
        assert!(bing_search_url("orca", 1, SearchKind::Images, "").contains("first=0"));
        // Noticias: interval real del filtro de Bing.
        assert!(bing_search_url("x", 1, SearchKind::News, "")
            .contains("bing.com/news/search?"));
        assert!(decoded(&bing_search_url("x", 1, SearchKind::News, "day"))
            .contains("qft=interval=\"7\""));
        assert!(decoded(&bing_search_url("x", 1, SearchKind::News, "week"))
            .contains("interval=\"8\""));
        assert!(decoded(&bing_search_url("x", 1, SearchKind::News, "month"))
            .contains("interval=\"9\""));
        let vid = bing_search_url("orca", 2, SearchKind::Videos, "");
        assert!(vid.contains("bing.com/videos/search?"), "{vid}");
        assert!(vid.contains("first=11"), "{vid}");
        // Valores inválidos caen a all/''.
        assert_eq!(SearchKind::from_str("nope"), SearchKind::All);
        let bad = bing_search_url("x", 1, SearchKind::from_str("nope"), "year");
        assert!(bad.contains("bing.com/search?"), "{bad}");
        assert!(!bad.contains("qft="), "{bad}");
        // Página se limita a 1..=20.
        assert!(!bing_search_url("x", 0, SearchKind::All, "").contains("first="));
        assert!(bing_search_url("x", 99, SearchKind::All, "").contains("first=191"));
    }

    #[test]
    fn kind_as_str_from_str_roundtrip() {
        for kind in [
            SearchKind::All,
            SearchKind::Images,
            SearchKind::News,
            SearchKind::Videos,
        ] {
            assert_eq!(SearchKind::from_str(kind.as_str()), kind);
        }
        assert_eq!(SearchKind::from_str(""), SearchKind::All);
    }

    #[test]
    fn suggest_url_encodes_like_encode_uri_component() {
        assert_eq!(
            bing_suggest_url("orca ballena"),
            "https://api.bing.com/qsonhs.aspx?q=orca%20ballena"
        );
        assert!(bing_suggest_url("¿qué?").contains("%C2%BFqu%C3%A9%3F"));
    }

    #[test]
    fn suggestions_parser_reads_qsonhs_payload() {
        let payload =
            r#"{"AS":{"Results":[{"Suggests":[{"Txt":"orca whale"},{"Txt":"orca"}]}]}}"#;
        assert_eq!(parse_suggestions(payload), vec!["orca whale", "orca"]);
        assert_eq!(parse_suggestions("nope"), Vec::<String>::new());
        assert_eq!(parse_suggestions(""), Vec::<String>::new());
    }

    #[test]
    fn highlight_marks_terms_accent_and_case_insensitive() {
        let parts = highlight_parts("orca océano", "La ORCA vive en el oceano");
        let matched: Vec<&str> = parts
            .iter()
            .filter(|(_, m)| *m)
            .map(|(t, _)| t.as_str())
            .collect();
        assert_eq!(matched, vec!["ORCA", "oceano"]);
        let joined: String = parts.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(joined, "La ORCA vive en el oceano");
        assert_eq!(
            highlight_parts("", "hola"),
            vec![("hola".to_string(), false)]
        );
        assert_eq!(highlight_parts("orca", ""), Vec::<(String, bool)>::new());
        // Acento en el texto, consulta sin acento (y ñ -> n como search.js).
        let parts = highlight_parts("oceano nino", "El océano y el niño");
        let matched: Vec<&str> = parts
            .iter()
            .filter(|(_, m)| *m)
            .map(|(t, _)| t.as_str())
            .collect();
        assert_eq!(matched, vec!["océano", "niño"]);
    }

    #[test]
    fn cache_separates_anon_rewards_and_expires() {
        let engine = SearchEngine::new();
        let anon = SearchEngine::cache_key("Orca ", 1, SearchKind::All, "", false);
        let rewards = SearchEngine::cache_key("orca", 1, SearchKind::All, "", true);
        assert_ne!(anon, rewards);
        // Misma consulta normalizada comparte clave; otra página no.
        assert_eq!(
            anon,
            SearchEngine::cache_key("orca", 1, SearchKind::All, "", false)
        );
        assert_ne!(
            anon,
            SearchEngine::cache_key("orca", 2, SearchKind::All, "", false)
        );

        let mut page = parse_web(WEB);
        page.from_cache = false;
        engine.cache_set(anon.clone(), page);
        let hit = engine.cache_get(&anon).expect("hit");
        assert!(hit.from_cache);
        assert!(hit.results.len() >= 5);
        assert!(engine.cache_get(&rewards).is_none());

        // Entrada vencida (TTL 5 min) no se sirve.
        let expired = {
            let mut cache = engine.cache.lock().unwrap();
            match Instant::now().checked_sub(Duration::from_secs(301)) {
                Some(old) => {
                    cache[0].1.at = old;
                    true
                }
                None => false,
            }
        };
        if expired {
            assert!(engine.cache_get(&anon).is_none());
        }

        engine.cache_set(anon.clone(), parse_web(WEB));
        engine.clear_cache();
        assert!(engine.cache_get(&anon).is_none());
    }

    #[test]
    fn cache_evicts_beyond_max() {
        let engine = SearchEngine::new();
        for i in 0..(CACHE_MAX + 5) {
            engine.cache_set(format!("k{i}"), empty_page(SearchKind::All));
        }
        assert!(engine.cache_get("k0").is_none());
        assert!(engine.cache_get(&format!("k{}", CACHE_MAX + 4)).is_some());
    }
}
