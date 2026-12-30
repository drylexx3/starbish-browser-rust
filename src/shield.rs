//! Escudo de Starbish: bloqueo de anuncios y rastreadores.
//!
//! Cómo bloquea de verdad: este módulo genera reglas en el formato JSON de
//! content blockers de WebKit (el mismo de Safari) y el padre las compila con
//! `UserContentFilterStore` y las aplica a cada `WebView`. El bloqueo real lo
//! hace ese filtro compilado dentro de WebKit, no código Rust por petición.
//!
//! Honestidad sobre el contador: los content filters de WebKit bloquean en
//! silencio, NO reportan qué bloquearon. Por eso [`Shield::classify`] existe
//! aparte: la UI puede contar/clasificar las URL de recursos que sí observe
//! (señales de carga/recursos que WebKit exponga, URL de la página, etc.)
//! pasándolas por `classify` y sumando con [`ShieldStats::record`]. Ese
//! contador es una estimación de lo que el filtro bloquea, no un reporte
//! exacto de WebKit: puede contar algo que el filtro dejó pasar (p. ej. una
//! navegación principal a una ruta `/ads/`, que el filtro no bloquea a
//! propósito) y puede no ver recursos que WebKit ni siquiera anunció.
//!
//! Fuentes de reglas:
//! 1. Semilla embebida: dominios reales conocidos de ads/trackers, para que
//!    el escudo funcione sin red desde el primer arranque.
//! 2. EasyList + EasyPrivacy descargadas con [`Shield::fetch_lists`] y
//!    cacheadas en disco; si la red falla se usa la caché.
//!
//! Limitaciones conocidas del parser de listas (a propósito, sin fingir
//! compatibilidad total con uBlock): solo se entienden reglas de red
//! `||dominio^` y `||dominio/ruta`. Se ignoran excepciones `@@`, reglas
//! cosméticas `##`, scriptlets, regex y reglas de substring sin `||`. Las
//! opciones tras `$` (p. ej. `$third-party`, `$domain=...`) se descartan, así
//! que una regla pensada solo para ciertos sitios se aplica en todos: es el
//! compromiso típico al convertir EasyList a content blockers de WebKit.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// URL oficial de EasyList (anuncios).
pub const EASYLIST_URL: &str = "https://easylist.to/easylist/easylist.txt";
/// URL oficial de EasyPrivacy (rastreadores).
pub const EASYPRIVACY_URL: &str = "https://easylist.to/easylist/easyprivacy.txt";

/// Tope de reglas que se emiten al JSON de WebKit. Safari históricamente
/// limita los content blockers a 50 000 reglas y un filtro que se pasa puede
/// fallar al compilar entero (cero bloqueo, peor que bloquear un poco
/// menos). Las reglas semilla van primero en el orden de emisión, así que si
/// las listas descargadas se pasan del tope, lo que se recorta es el final
/// de las listas, nunca la semilla.
const MAX_WEBKIT_RULES: usize = 50_000;

/// Qué clase de cosa bloquea una regla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockKind {
    /// Anuncio / red publicitaria / afiliado.
    Ad,
    /// Rastreador: analítica, píxel, fingerprinting, atribución.
    Tracker,
}

/// Contador para la UI. Ver la nota de honestidad del módulo: cuenta lo que
/// la UI detecte vía [`Shield::classify`], no un reporte de WebKit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShieldStats {
    pub total: u64,
    pub ads: u64,
    pub trackers: u64,
}

impl ShieldStats {
    /// Suma un bloqueo detectado de la clase dada.
    pub fn record(&mut self, kind: BlockKind) {
        self.total += 1;
        match kind {
            BlockKind::Ad => self.ads += 1,
            BlockKind::Tracker => self.trackers += 1,
        }
    }

    /// Vuelve el contador a cero (p. ej. al cambiar de página).
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Dominios semilla de anuncios: redes publicitarias, SSP/DSP, afiliados y
/// hosts concretos de anuncios de plataformas grandes. Cuando la plataforma
/// también sirve contenido legítimo (Google, Facebook, Apple...) solo se
/// lista el host de anuncios, nunca el dominio principal.
const SEED_AD_DOMAINS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "adservice.google.com",
    "fundingchoicesmessages.google.com",
    "adtrafficquality.google",
    "amazon-adsystem.com",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "pubmatic.com",
    "rubiconproject.com",
    "openx.net",
    "appnexus.com",
    "adnxs.com",
    "xandr.com",
    "smartadserver.com",
    "adform.net",
    "casalemedia.com",
    "indexww.com",
    "yieldmo.com",
    "sharethrough.com",
    "triplelift.com",
    "33across.com",
    "sovrn.com",
    "lijit.com",
    "media.net",
    "adroll.com",
    "adsrvr.org",
    "thetradedesk.com",
    "bidswitch.net",
    "contextweb.com",
    "gumgum.com",
    "undertone.com",
    "teads.tv",
    "spotxchange.com",
    "spotx.tv",
    "springserve.com",
    "freewheel.tv",
    "innovid.com",
    "flashtalking.com",
    "sizmek.com",
    "adition.com",
    "yieldlab.net",
    "improvedigital.com",
    "districtm.io",
    "pulsepoint.com",
    "conversantmedia.com",
    "mathtag.com",
    "revcontent.com",
    "mgid.com",
    "adblade.com",
    "content.ad",
    "popads.net",
    "popcash.net",
    "propellerads.com",
    "adsterra.com",
    "exoclick.com",
    "juicyads.com",
    "trafficjunky.com",
    "hilltopads.com",
    "clickadu.com",
    "onclickads.net",
    "adcash.com",
    "yllix.com",
    "bidvertiser.com",
    "infolinks.com",
    "viglink.com",
    "skimresources.com",
    "dianomi.com",
    "plista.com",
    "ligatus.com",
    "smartclip.com",
    "nativo.com",
    "kargo.com",
    "rtbhouse.com",
    "weborama.com",
    "nugg.ad",
    "adskeeper.co.uk",
    "awin1.com",
    "tradedoubler.com",
    "anrdoezrs.net",
    "dpbolvw.net",
    "jdoqocy.com",
    "kqzyfj.com",
    "tkqlhce.com",
    "linksynergy.com",
    "shareasale.com",
    "getadmiral.com",
    "blockthrough.com",
    "uponit.com",
    "static.ads-twitter.com",
    "px.ads.linkedin.com",
    "ads.tiktok.com",
    "gemini.yahoo.com",
    "iadsdk.apple.com",
    "api-adservices.apple.com",
    "samsungads.com",
    "ads.roku.com",
    "hsadspixel.net",
    "everesttech.net",
];

/// Dominios semilla de rastreadores: analítica, píxeles de plataformas,
/// session replay, fingerprinting, brokers de datos y atribución móvil.
/// Igual que arriba: hosts concretos cuando el dominio principal es legítimo
/// (connect.facebook.net, no facebook.com).
const SEED_TRACKER_DOMAINS: &[&str] = &[
    "google-analytics.com",
    "googletagmanager.com",
    "googleoptimize.com",
    "hotjar.com",
    "segment.com",
    "segment.io",
    "mixpanel.com",
    "mxpnl.com",
    "amplitude.com",
    "fullstory.com",
    "clarity.ms",
    "bat.bing.com",
    "c.bing.com",
    "connect.facebook.net",
    "analytics.twitter.com",
    "snap.licdn.com",
    "ct.pinterest.com",
    "analytics.tiktok.com",
    "sc-static.net",
    "tr.snapchat.com",
    "events.redditmedia.com",
    "alb.reddit.com",
    "q.quora.com",
    "analytics.query.yahoo.com",
    "quantserve.com",
    "quantcount.com",
    "scorecardresearch.com",
    "imrworldwide.com",
    "chartbeat.com",
    "chartbeat.net",
    "parsely.com",
    "nr-data.net",
    "mouseflow.com",
    "luckyorange.com",
    "crazyegg.com",
    "optimizely.com",
    "vwo.com",
    "visualwebsiteoptimizer.com",
    "abtasty.com",
    "kissmetrics.com",
    "heapanalytics.com",
    "pendo.io",
    "onesignal.com",
    "pushwoosh.com",
    "braze.com",
    "iterable.com",
    "customer.io",
    "hs-scripts.com",
    "hs-analytics.net",
    "marketo.net",
    "mktoresp.com",
    "pardot.com",
    "eloqua.com",
    "adobedtm.com",
    "demdex.net",
    "omtrdc.net",
    "bluekai.com",
    "krxd.net",
    "exelator.com",
    "agkn.com",
    "rlcdn.com",
    "liveramp.com",
    "tapad.com",
    "zqtk.net",
    "addthis.com",
    "sharethis.com",
    "mc.yandex.ru",
    "statcounter.com",
    "histats.com",
    "sitemeter.com",
    "extremetracking.com",
    "clicky.com",
    "getclicky.com",
    "woopra.com",
    "gosquared.com",
    "inspectlet.com",
    "logrocket.com",
    "logrocket.io",
    "smartlook.com",
    "sessioncam.com",
    "decibelinsight.net",
    "contentsquare.net",
    "quantummetric.com",
    "glassboxdigital.io",
    "usabilla.com",
    "qualaroo.com",
    "survicate.com",
    "posthog.com",
    "branch.io",
    "app.link",
    "bnc.lt",
    "adjust.com",
    "appsflyer.com",
    "kochava.com",
    "singular.net",
    "tenjin.io",
    "w55c.net",
    "dataxu.com",
    "lotame.com",
    "crwdcntrl.net",
    "eyeota.net",
    "semasio.net",
    "admantx.com",
    "peer39.net",
    "integralads.com",
    "adsafeprotected.com",
    "moatads.com",
    "doubleverify.com",
    "confiant-integrations.net",
    "adloox.com",
    "meetrics.net",
    "batch.com",
    "pushengage.com",
    "subscribers.com",
    "izooto.com",
    "webpushr.com",
    "static.klaviyo.com",
    "a.klaviyo.com",
    "attn.tv",
];

/// Segmentos de ruta que, tal cual, delatan infraestructura de anuncios.
/// Se comparan contra segmentos completos de la ruta (entre `/`), no como
/// substring, para no tumbar slugs legítimos tipo `/wiki/Ads`... ojo, ese
/// sí caería: un segmento exacto "ads" se trata como anuncio venga de donde
/// venga. Es el compromiso de las reglas genéricas de ruta; por eso en el
/// JSON de WebKit estas reglas no bloquean documentos (navegación), solo
/// subrecursos.
const AD_PATH_SEGMENTS: &[&str] = &[
    "ads",
    "adserver",
    "ad-server",
    "adservice",
    "adservices",
    "pagead",
    "bannerads",
    "adframe",
    "adclick",
    "adlog",
    "adtrack",
    "adview",
    "adcall",
    "adrequest",
    "adcontent",
    "adunit",
    "adslot",
];

/// Substrings dentro de un segmento de ruta que delatan anuncios
/// (p. ej. `adsbygoogle.js`, `show_ads_impl.js`).
const AD_PATH_SUBSTRINGS: &[&str] = &[
    "adsbygoogle",
    "google_ads",
    "show_ads",
    "ad_iframe",
    "doubleclick",
];

/// Nombres de archivo/segmento típicos de rastreadores conocidos.
const TRACKER_PATH_FILES: &[&str] = &[
    "analytics.js",
    "ga.js",
    "gtag.js",
    "fbevents.js",
    "clarity.js",
    "hotjar.js",
];

/// Reglas genéricas de ruta para el JSON de WebKit, espejo de las listas de
/// arriba (mantener en sincronía con `AD_PATH_SEGMENTS`,
/// `AD_PATH_SUBSTRINGS` y `TRACKER_PATH_FILES`). Regex deliberadamente
/// simples, dentro del subconjunto que WebKit acepta en content blockers:
/// una sola regex inválida tumba la compilación del filtro entero.
const JSON_PATH_FILTERS: &[&str] = &[
    // Segmentos de anuncios (espejo de AD_PATH_SEGMENTS).
    r"^https?://[^/]+/(.*/)?ads/.*",
    r"^https?://[^/]+/(.*/)?adserver/.*",
    r"^https?://[^/]+/(.*/)?ad-server/.*",
    r"^https?://[^/]+/(.*/)?adservice/.*",
    r"^https?://[^/]+/(.*/)?adservices/.*",
    r"^https?://[^/]+/(.*/)?pagead/.*",
    r"^https?://[^/]+/(.*/)?bannerads/.*",
    r"^https?://[^/]+/(.*/)?adframe/.*",
    r"^https?://[^/]+/(.*/)?adclick/.*",
    r"^https?://[^/]+/(.*/)?adlog/.*",
    r"^https?://[^/]+/(.*/)?adtrack/.*",
    r"^https?://[^/]+/(.*/)?adview/.*",
    r"^https?://[^/]+/(.*/)?adcall/.*",
    r"^https?://[^/]+/(.*/)?adrequest/.*",
    r"^https?://[^/]+/(.*/)?adcontent/.*",
    r"^https?://[^/]+/(.*/)?adunit/.*",
    r"^https?://[^/]+/(.*/)?adslot/.*",
    // Substrings de anuncios (espejo de AD_PATH_SUBSTRINGS).
    r"^https?://[^/]+/.*adsbygoogle.*",
    r"^https?://[^/]+/.*google_ads.*",
    r"^https?://[^/]+/.*show_ads.*",
    r"^https?://[^/]+/.*ad_iframe.*",
    r"^https?://[^/]+/.*doubleclick.*",
    // Archivos de rastreadores (espejo de TRACKER_PATH_FILES + /gtag/js).
    r"^https?://[^/]+/(.*/)?[^/]*analytics[^/]*",
    r"^https?://[^/]+/(.*/)?ga\.js.*",
    r"^https?://[^/]+/(.*/)?gtag\.js.*",
    r"^https?://[^/]+/(.*/)?gtag/.*",
    r"^https?://[^/]+/(.*/)?fbevents\.js.*",
    r"^https?://[^/]+/(.*/)?clarity\.js.*",
    r"^https?://[^/]+/(.*/)?hotjar\.js.*",
];

/// Tipos de recurso que bloquean las reglas de ruta: todo subrecurso, pero
/// no `document`, para no impedir navegar a mano a una página cuya ruta
/// contenga `/ads/`. Las reglas de dominio no usan esto: usan
/// `load-type: third-party`, que sí bloquea iframes de anuncios (son
/// documentos de terceros) pero deja navegar directo al dominio.
const SUBRESOURCE_TYPES: &[&str] = &[
    "image",
    "style-sheet",
    "script",
    "font",
    "raw",
    "svg-document",
    "media",
    "popup",
    "ping",
    "other",
];

/// El escudo: conjunto de reglas de dominio y de dominio+ruta, con su clase.
pub struct Shield {
    /// Dominio (o host concreto) -> clase. El match es por sufijo de
    /// etiquetas: una regla `doubleclick.net` cubre `ads.doubleclick.net`
    /// pero no `notdoubleclick.net` ni `doubleclick.net.evil.com`.
    domains: HashMap<String, BlockKind>,
    /// Orden de inserción de `domains` (semilla primero) para emitir el JSON
    /// de forma determinista y recortar por el final si se pasa del tope.
    order: Vec<String>,
    /// Reglas `||dominio/ruta` de las listas: dominio -> prefijos de ruta.
    /// Guardarlas aparte evita el sobrebloqueo de convertir
    /// `||google.com/pagead/` en "bloquea google.com entero".
    path_rules: HashMap<String, Vec<(String, BlockKind)>>,
    /// Claves (dominio, prefijo) ya presentes, para deduplicar.
    path_rule_keys: HashSet<(String, String)>,
    path_rule_count: usize,
}

impl Default for Shield {
    fn default() -> Self {
        Self::new()
    }
}

impl Shield {
    /// Escudo con solo las reglas semilla embebidas (sin red).
    pub fn new() -> Self {
        let mut shield = Shield {
            domains: HashMap::new(),
            order: Vec::new(),
            path_rules: HashMap::new(),
            path_rule_keys: HashSet::new(),
            path_rule_count: 0,
        };
        for domain in SEED_AD_DOMAINS {
            shield.add_domain(domain.to_string(), BlockKind::Ad);
        }
        for domain in SEED_TRACKER_DOMAINS {
            shield.add_domain(domain.to_string(), BlockKind::Tracker);
        }
        shield
    }

    /// Total de reglas: dominios + reglas dominio+ruta. (Las reglas
    /// genéricas de ruta del JSON no cuentan aquí; son fijas.)
    pub fn rule_count(&self) -> usize {
        self.domains.len() + self.path_rule_count
    }

    /// Solo reglas de dominio (semilla + listas).
    pub fn domain_count(&self) -> usize {
        self.domains.len()
    }

    /// Clasifica una URL: `Some(kind)` si el escudo la bloquearía.
    ///
    /// Orden: regla de dominio (por sufijo de etiquetas del host), regla
    /// dominio+ruta de las listas, y por último patrones genéricos de ruta.
    /// Acepta URL completas y también hosts pelados (`doubleclick.net/x`),
    /// a los que se les supone `https://`. URL sin host (`about:blank`,
    /// `data:...`) devuelven `None`.
    pub fn classify(&self, url: &str) -> Option<BlockKind> {
        let parsed = parse_url(url)?;
        let host = normalize_host(parsed.host_str()?);

        for suffix in host_suffixes(&host) {
            if let Some(kind) = self.domains.get(suffix) {
                return Some(*kind);
            }
        }

        let path = parsed.path().to_ascii_lowercase();
        for suffix in host_suffixes(&host) {
            if let Some(rules) = self.path_rules.get(suffix) {
                for (prefix, kind) in rules {
                    if path.starts_with(prefix.as_str()) {
                        return Some(*kind);
                    }
                }
            }
        }

        classify_path(&path)
    }

    /// JSON de content blockers de WebKit con todas las reglas, listo para
    /// `UserContentFilterStore::save` (el padre decide el identificador).
    ///
    /// - Dominio: `^https?://([^/]*\.)?dominio\.com/.*` con
    ///   `load-type: third-party` (bloquea el dominio embebido en otros
    ///   sitios, incluidos iframes; deja navegar directo a él).
    /// - Dominio+ruta: mismo patrón con el prefijo de ruta escapado, sin
    ///   `load-type` (también caza rutas de anuncios first-party), pero
    ///   solo subrecursos.
    /// - Genéricas de ruta: [`JSON_PATH_FILTERS`], solo subrecursos.
    ///
    /// Si hay más reglas que [`MAX_WEBKIT_RULES`], se emiten las primeras
    /// (semilla y listas en orden de carga) y se recorta el resto; las
    /// genéricas de ruta siempre entran.
    pub fn webkit_rules_json(&self) -> String {
        let budget = MAX_WEBKIT_RULES.saturating_sub(JSON_PATH_FILTERS.len());
        let mut rules: Vec<serde_json::Value> =
            Vec::with_capacity(self.rule_count().min(MAX_WEBKIT_RULES));

        for domain in &self.order {
            if rules.len() >= budget {
                break;
            }
            rules.push(serde_json::json!({
                "trigger": {
                    "url-filter": format!(
                        r"^https?://([^/]*\.)?{}/.*",
                        escape_regex(domain)
                    ),
                    "load-type": ["third-party"],
                },
                "action": { "type": "block" },
            }));
        }

        // Dominio+ruta, en orden alfabético de dominio para que el JSON sea
        // determinista entre arranques.
        let mut path_domains: Vec<&String> = self.path_rules.keys().collect();
        path_domains.sort();
        'path_rules: for domain in path_domains {
            for (prefix, _kind) in &self.path_rules[domain] {
                if rules.len() >= budget {
                    break 'path_rules;
                }
                rules.push(serde_json::json!({
                    "trigger": {
                        "url-filter": format!(
                            r"^https?://([^/]*\.)?{}{}.*",
                            escape_regex(domain),
                            escape_regex(prefix)
                        ),
                        "resource-type": SUBRESOURCE_TYPES,
                    },
                    "action": { "type": "block" },
                }));
            }
        }

        for filter in JSON_PATH_FILTERS {
            rules.push(serde_json::json!({
                "trigger": {
                    "url-filter": filter,
                    "resource-type": SUBRESOURCE_TYPES,
                },
                "action": { "type": "block" },
            }));
        }

        serde_json::Value::Array(rules).to_string()
    }

    /// Añade reglas desde texto en formato EasyList. Devuelve cuántas reglas
    /// nuevas entraron (los duplicados no cuentan).
    ///
    /// Se entiende `||dominio^`, `||dominio` y `||dominio/ruta`; todo lo
    /// demás (comentarios `!`, cabecera `[...]`, excepciones `@@`,
    /// cosméticas `##` y variantes, reglas sin `||`) se ignora. Las
    /// opciones tras `$` se descartan. La clase de lo añadido es `kind`
    /// (EasyList -> `Ad`, EasyPrivacy -> `Tracker`); si un dominio ya estaba
    /// (p. ej. en la semilla) conserva su clase original.
    pub fn add_list_text(&mut self, text: &str, kind: BlockKind) -> usize {
        let mut added = 0;
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty()
                || line.starts_with('!')
                || line.starts_with('[')
                || line.starts_with("@@")
                || line.contains("##")
                || line.contains("#@#")
                || line.contains("#$#")
                || line.contains("#?#")
                || line.contains("#%#")
            {
                continue;
            }
            let Some(rest) = line.strip_prefix("||") else {
                continue;
            };
            // Fuera opciones $... (ver limitaciones en la doc del módulo).
            let rest = rest.split('$').next().unwrap_or("");

            let rest = rest.strip_prefix("*.").unwrap_or(rest);
            let host_end = rest
                .find(|c| matches!(c, '^' | '/' | '*' | ':' | '?'))
                .unwrap_or(rest.len());
            let host_raw = &rest[..host_end];
            let host = normalize_host(host_raw);
            if !valid_host(&host) {
                continue;
            }

            let after = &rest[host_end..];
            if let Some(path) = after.strip_prefix('/') {
                // ||dominio/ruta: prefijo hasta el separador ^, comodín * o
                // query ?. Ruta vacía (||dominio/) = regla de dominio.
                let path_end = path
                    .find(|c| matches!(c, '^' | '*' | '?'))
                    .unwrap_or(path.len());
                let path = &path[..path_end];
                if !path.is_empty() {
                    let prefix = format!("/{}", path.to_ascii_lowercase());
                    if self.add_path_rule(host, prefix, kind) {
                        added += 1;
                    }
                    continue;
                }
            }
            if self.add_domain(host, kind) {
                added += 1;
            }
        }
        added
    }

    /// Descarga EasyList y EasyPrivacy, las cachea en `cache_dir`
    /// (`easylist.txt` / `easyprivacy.txt`, con una línea de comentario con
    /// la fecha de descarga) y añade sus reglas. Si la red falla para una
    /// lista, se usa su caché si existe. Devuelve cuántas reglas nuevas
    /// entraron en total; `Err` solo si no se pudo cargar ninguna lista ni
    /// de red ni de caché.
    pub fn fetch_lists(&mut self, cache_dir: &Path) -> Result<usize, String> {
        std::fs::create_dir_all(cache_dir)
            .map_err(|e| format!("no se pudo crear {}: {e}", cache_dir.display()))?;

        let agent: ureq::Agent = ureq::Agent::config_builder()
                .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
            .timeout_global(Some(Duration::from_secs(60)))
            .build()
            .into();

        let lists = [
            (EASYLIST_URL, "easylist.txt", BlockKind::Ad),
            (EASYPRIVACY_URL, "easyprivacy.txt", BlockKind::Tracker),
        ];
        let mut total_added = 0;
        let mut loaded = 0;
        let mut errors: Vec<String> = Vec::new();

        for (url, file_name, kind) in lists {
            let cache_path = cache_dir.join(file_name);
            match download(&agent, url) {
                Ok(text) => {
                    let stamped =
                        format!("! Starbish cache {}\n{}", today_string(), text);
                    // Cachear es best-effort: si el disco falla, las reglas
                    // descargadas igual se aplican en esta sesión.
                    let _ = write_atomic(&cache_path, &stamped);
                    total_added += self.add_list_text(&text, kind);
                    loaded += 1;
                }
                Err(download_error) => match std::fs::read_to_string(&cache_path) {
                    Ok(cached) => {
                        total_added += self.add_list_text(&cached, kind);
                        loaded += 1;
                    }
                    Err(_) => errors.push(format!("{url}: {download_error}")),
                },
            }
        }

        if loaded == 0 {
            Err(format!(
                "sin red y sin caché para las listas: {}",
                errors.join("; ")
            ))
        } else {
            Ok(total_added)
        }
    }

    fn add_domain(&mut self, domain: String, kind: BlockKind) -> bool {
        if self.domains.contains_key(&domain) {
            return false;
        }
        self.order.push(domain.clone());
        self.domains.insert(domain, kind);
        true
    }

    fn add_path_rule(&mut self, domain: String, prefix: String, kind: BlockKind) -> bool {
        if !self.path_rule_keys.insert((domain.clone(), prefix.clone())) {
            return false;
        }
        self.path_rules.entry(domain).or_default().push((prefix, kind));
        self.path_rule_count += 1;
        true
    }
}

/// ¿Es `host` un dominio rastreador de la semilla (o subdominio de uno)?
/// Solo mira la semilla embebida, no listas descargadas; para el conjunto
/// completo usa [`Shield::classify`]. Espera un host (`connect.facebook.net`),
/// aunque tolera que le pasen una URL.
pub fn is_tracker_domain(host: &str) -> bool {
    seed_matches(host, SEED_TRACKER_DOMAINS)
}

/// ¿Es `host` un dominio de anuncios de la semilla (o subdominio de uno)?
/// Mismas notas que [`is_tracker_domain`].
pub fn is_ad_domain(host: &str) -> bool {
    seed_matches(host, SEED_AD_DOMAINS)
}

/// Extrae el host normalizado (minúsculas, sin punto final) de una URL o de
/// un host pelado. `None` si no hay host.
pub fn host_of(url: &str) -> Option<String> {
    let parsed = parse_url(url)?;
    Some(normalize_host(parsed.host_str()?))
}

fn seed_matches(host: &str, seed: &[&str]) -> bool {
    let host = match host_of(host) {
        Some(host) => host,
        None => normalize_host(host),
    };
    let suffixes: Vec<String> = host_suffixes(&host).map(|s| s.to_string()).collect();
    suffixes.iter().any(|suffix| seed.contains(&suffix.as_str()))
}

/// Parsea una URL; si no trae esquema, supone `https://`.
fn parse_url(url: &str) -> Option<url::Url> {
    let url = url.trim();
    if url.is_empty() {
        return None;
    }
    if let Ok(parsed) = url::Url::parse(url) {
        // "example.com/x" parsea como esquema "example.com": eso no es una
        // URL con host, es un host pelado. Solo se acepta el parseo directo
        // si trae host o si el esquema es de los sin host (about:, data:).
        if parsed.host_str().is_some() || !parsed.scheme().contains('.') {
            return Some(parsed);
        }
    }
    if let Some(rest) = url.strip_prefix("//") {
        url::Url::parse(&format!("https://{rest}")).ok()
    } else {
        url::Url::parse(&format!("https://{url}")).ok()
    }
}

fn normalize_host(host: &str) -> String {
    host.trim()
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

/// Sufijos por etiquetas: `a.b.example.com`, `b.example.com`,
/// `example.com`, `com`. Así el match de dominio nunca cruza etiquetas.
fn host_suffixes(host: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(host), |h| h.split_once('.').map(|(_, rest)| rest))
}

/// Host plausible para una regla: al menos dos etiquetas, solo caracteres de
/// hostname (o IP). Rechaza comodines y basura de las listas.
fn valid_host(host: &str) -> bool {
    if host.len() < 4 || !host.contains('.') || host.contains("..") {
        return false;
    }
    if host.starts_with(['.', '-']) || host.ends_with(['.', '-']) {
        return false;
    }
    host.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// Patrones genéricos de ruta (la ruta ya viene en minúsculas).
fn classify_path(path: &str) -> Option<BlockKind> {
    for segment in path.split('/').filter(|s| !s.is_empty()) {
        if AD_PATH_SEGMENTS.contains(&segment)
            || AD_PATH_SUBSTRINGS.iter().any(|sub| segment.contains(sub))
        {
            return Some(BlockKind::Ad);
        }
        if TRACKER_PATH_FILES.contains(&segment)
            || segment == "gtag"
            || segment.contains("analytics")
        {
            return Some(BlockKind::Tracker);
        }
    }
    None
}

/// Escapa un literal para meterlo en la regex de un content blocker.
fn escape_regex(literal: &str) -> String {
    let mut escaped = String::with_capacity(literal.len());
    for c in literal.chars() {
        if matches!(
            c,
            '.' | '+' | '*' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '^' | '$' | '\\'
        ) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

fn download(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    let mut response = agent
        .get(url)
        .header("User-Agent", "Starbish Browser/1.8 (shield list fetch)")
        .header("Accept-Encoding", "identity")
        .call()
        .map_err(|e| e.to_string())?;
    response
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())
}

/// Escribe vía archivo temporal + rename, para no dejar una caché a medias
/// si el proceso muere en mitad de la escritura.
fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    let tmp_path = path.with_extension("tmp");
    std::fs::write(&tmp_path, contents)?;
    std::fs::rename(&tmp_path, path)
}

/// Fecha de hoy en UTC, `YYYY-MM-DD`, sin depender de chrono.
fn today_string() -> String {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86_400) as i64)
        .unwrap_or(0);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Días desde 1970-01-01 -> (año, mes, día). Algoritmo civil de Hinnant.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { y + 1 } else { y }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_has_at_least_120_domains() {
        let shield = Shield::new();
        assert!(
            shield.domain_count() >= 120,
            "semilla demasiado pequeña: {}",
            shield.domain_count()
        );
        // Sin duplicados entre semilla de ads y de trackers.
        assert_eq!(
            shield.domain_count(),
            SEED_AD_DOMAINS.len() + SEED_TRACKER_DOMAINS.len()
        );
    }

    #[test]
    fn classify_seed_domains_and_subdomains() {
        let shield = Shield::new();
        assert_eq!(
            shield.classify("https://www.google-analytics.com/analytics.js"),
            Some(BlockKind::Tracker)
        );
        assert_eq!(
            shield.classify("https://www.googletagmanager.com/gtag/js?id=G-1"),
            Some(BlockKind::Tracker)
        );
        assert_eq!(
            shield.classify("https://connect.facebook.net/en_US/fbevents.js"),
            Some(BlockKind::Tracker)
        );
        assert_eq!(
            shield.classify("https://static.hotjar.com/c/hotjar-123.js"),
            Some(BlockKind::Tracker)
        );
        assert_eq!(
            shield.classify("https://googleads.g.doubleclick.net/pagead/id"),
            Some(BlockKind::Ad)
        );
        assert_eq!(
            shield.classify("https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js"),
            Some(BlockKind::Ad)
        );
        assert_eq!(
            shield.classify("https://ads.taboola.com/libtrc/x/loader.js"),
            Some(BlockKind::Ad)
        );
        // Host pelado, sin esquema.
        assert_eq!(
            shield.classify("doubleclick.net/instream/ad_status.js"),
            Some(BlockKind::Ad)
        );
    }

    #[test]
    fn classify_does_not_block_normal_domains() {
        let shield = Shield::new();
        for url in [
            "https://en.wikipedia.org/wiki/Advertising",
            "https://example.com/",
            "https://example.com/blog/mi-articulo",
            "https://www.google.com/search?q=ads",
            "https://mail.google.com/mail/u/0/",
            "https://www.facebook.com/",
            "https://www.youtube.com/watch?v=abc",
            "https://github.com/rust-lang/rust",
            // Parecidos que NO son el dominio bloqueado.
            "https://notdoubleclick.net/",
            "https://doubleclick.net.evil.com/",
            "https://evil-doubleclick.net/",
            "about:blank",
            "data:text/html,hola",
        ] {
            assert_eq!(shield.classify(url), None, "no debería bloquear {url}");
        }
    }

    #[test]
    fn classify_generic_path_patterns() {
        let shield = Shield::new();
        assert_eq!(
            shield.classify("https://noticias.example/ads/banner.js"),
            Some(BlockKind::Ad)
        );
        assert_eq!(
            shield.classify("https://noticias.example/static/adserver/serve.js"),
            Some(BlockKind::Ad)
        );
        assert_eq!(
            shield.classify("https://noticias.example/js/adsbygoogle.js"),
            Some(BlockKind::Ad)
        );
        assert_eq!(
            shield.classify("https://noticias.example/js/analytics.js"),
            Some(BlockKind::Tracker)
        );
        assert_eq!(
            shield.classify("https://noticias.example/gtag/js?id=G-1"),
            Some(BlockKind::Tracker)
        );
        // "loads.js" contiene "ads.js" como substring: no debe caer.
        assert_eq!(
            shield.classify("https://noticias.example/js/loads.js"),
            None
        );
    }

    #[test]
    fn webkit_json_is_valid_and_contains_rules() {
        let shield = Shield::new();
        let json = shield.webkit_rules_json();
        let parsed: serde_json::Value =
            serde_json::from_str(&json).expect("JSON de content blockers inválido");
        let rules = parsed.as_array().expect("la raíz debe ser un array");
        // Una regla por dominio semilla + las genéricas de ruta.
        assert_eq!(rules.len(), shield.domain_count() + JSON_PATH_FILTERS.len());

        let filters: Vec<&str> = rules
            .iter()
            .map(|rule| {
                assert_eq!(rule["action"]["type"], "block");
                rule["trigger"]["url-filter"]
                    .as_str()
                    .expect("toda regla lleva url-filter")
            })
            .collect();
        assert!(filters.contains(&r"^https?://([^/]*\.)?doubleclick\.net/.*"));
        assert!(filters.contains(&r"^https?://([^/]*\.)?google-analytics\.com/.*"));
        assert!(filters.contains(&r"^https?://[^/]+/(.*/)?ads/.*"));

        // Las reglas de dominio son solo de terceros: navegar directo al
        // dominio no se bloquea, embeberlo sí.
        let doubleclick = rules
            .iter()
            .find(|rule| {
                rule["trigger"]["url-filter"]
                    == r"^https?://([^/]*\.)?doubleclick\.net/.*"
            })
            .expect("falta la regla de doubleclick");
        assert_eq!(doubleclick["trigger"]["load-type"][0], "third-party");
    }

    #[test]
    fn add_list_text_parses_easylist_and_ignores_the_rest() {
        let mut shield = Shield::new();
        let before = shield.rule_count();
        let text = "\
! Comentario de la lista
[Adblock Plus 2.0]
||ads.example-network.com^
||tracker.example.org^$third-party
||*.wildcard-ads.example.net^
@@||ads.example-network.com^$document
example.com##.banner
example.com#@#.banner
##.generic-ad
/ads/banner/*
|https://single-pipe.example/*
||ads.example-network.com^
||google.com/pagead/
esto no es una regla
";
        let added = shield.add_list_text(text, BlockKind::Ad);
        // 3 dominios nuevos + 1 regla dominio+ruta; el duplicado no cuenta.
        assert_eq!(added, 4);
        assert_eq!(shield.rule_count(), before + 4);

        assert_eq!(
            shield.classify("https://x.ads.example-network.com/banner.js"),
            Some(BlockKind::Ad)
        );
        assert_eq!(
            shield.classify("https://tracker.example.org/pixel.gif"),
            Some(BlockKind::Ad)
        );
        assert_eq!(
            shield.classify("https://sub.wildcard-ads.example.net/a.js"),
            Some(BlockKind::Ad)
        );
        // ||google.com/pagead/ no convierte google.com entero en anuncio.
        assert_eq!(
            shield.classify("https://www.google.com/pagead/conversion.js"),
            Some(BlockKind::Ad)
        );
        assert_eq!(shield.classify("https://www.google.com/search"), None);

        // La regla dominio+ruta también sale en el JSON, con la ruta escapada.
        let parsed: serde_json::Value =
            serde_json::from_str(&shield.webkit_rules_json()).unwrap();
        let filters: Vec<&str> = parsed
            .as_array()
            .unwrap()
            .iter()
            .map(|rule| rule["trigger"]["url-filter"].as_str().unwrap())
            .collect();
        assert!(filters.contains(&r"^https?://([^/]*\.)?google\.com/pagead/.*"));
        assert!(filters.contains(&r"^https?://([^/]*\.)?ads\.example-network\.com/.*"));
    }

    #[test]
    fn add_list_text_keeps_seed_classification() {
        let mut shield = Shield::new();
        // google-analytics ya es Tracker en la semilla; EasyList (Ad) no lo
        // reclasifica ni lo cuenta como nuevo.
        let added = shield.add_list_text("||google-analytics.com^\n", BlockKind::Ad);
        assert_eq!(added, 0);
        assert_eq!(
            shield.classify("https://www.google-analytics.com/collect"),
            Some(BlockKind::Tracker)
        );
    }

    #[test]
    fn stats_record_and_reset() {
        let mut stats = ShieldStats::default();
        stats.record(BlockKind::Ad);
        stats.record(BlockKind::Tracker);
        stats.record(BlockKind::Tracker);
        assert_eq!(stats.total, 3);
        assert_eq!(stats.ads, 1);
        assert_eq!(stats.trackers, 2);
        stats.reset();
        assert_eq!(stats, ShieldStats::default());
    }

    #[test]
    fn seed_domain_helpers() {
        assert!(is_tracker_domain("connect.facebook.net"));
        assert!(is_tracker_domain("x.connect.facebook.net"));
        assert!(!is_tracker_domain("facebook.com"));
        assert!(is_ad_domain("doubleclick.net"));
        assert!(is_ad_domain("https://googleads.g.doubleclick.net/x"));
        assert!(!is_ad_domain("example.com"));
        assert_eq!(
            host_of("https://WWW.Example.COM./ruta").as_deref(),
            Some("www.example.com")
        );
    }

    #[test]
    fn civil_date_conversion() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        // 2026-12-29: días desde epoch calculados a mano
        // (2026-01-01 = 20454; +362 días = 2026-12-29 en año no bisiesto).
        assert_eq!(civil_from_days(20_816), (2026, 12, 29));
    }
}
