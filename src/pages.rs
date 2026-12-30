//! Páginas internas de Starbish como widgets GTK nativos (Rust).
//! Nada de HTML/JS: inicio, resultados, ajustes, marcadores, atajos
//! y error se construyen con los mismos tokens de la 1.8.

use crate::icons;
use crate::search::{SearchKind, SearchPage};
use crate::shortcuts;
use crate::store;
use crate::url;
use crate::{icon_button, label, App, Tab, VERSION};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Entry, Orientation, Picture, Spinner, Switch};
use std::rc::Rc;

pub fn internal_title(url: &str) -> &'static str {
    if url.starts_with("starbish://search") {
        "Buscar en Starbish"
    } else if url.starts_with("starbish://settings") {
        "Ajustes — Starbish"
    } else if url.starts_with("starbish://bookmarks") {
        "Marcadores — Starbish"
    } else if url.starts_with("starbish://shortcuts") {
        "Atajos — Starbish"
    } else {
        "Nueva pestaña — Starbish"
    }
}

fn page_root() -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 0);
    root.add_css_class("page");
    root.set_vexpand(true);
    root.set_hexpand(true);
    root
}

fn centered(content: &GtkBox, max_width: i32) -> GtkBox {
    let wrap = GtkBox::new(Orientation::Horizontal, 0);
    wrap.set_halign(gtk4::Align::Center);
    content.set_size_request(max_width, -1);
    wrap.append(content);
    wrap
}

pub fn build_internal(app: &Rc<App>, tab: &Rc<Tab>, url: &str) -> gtk4::Widget {
    if url.starts_with("starbish://search") {
        build_search(app, tab, url).upcast()
    } else if url.starts_with("starbish://settings") {
        build_settings(app, tab, url.contains("#rewards")).upcast()
    } else if url.starts_with("starbish://bookmarks") {
        build_bookmarks(app, tab).upcast()
    } else if url.starts_with("starbish://shortcuts") {
        build_shortcuts(app, tab).upcast()
    } else {
        build_start(app, tab).upcast()
    }
}

// ------------------------------------------------------------------ inicio

fn build_start(app: &Rc<App>, tab: &Rc<Tab>) -> GtkBox {
    let root = page_root();
    root.set_valign(gtk4::Align::Center);
    let col = GtkBox::new(Orientation::Vertical, 18);
    col.set_halign(gtk4::Align::Center);
    col.set_margin_top(36);
    col.set_margin_bottom(28);

    let logo = icons::brand_image(96);
    logo.set_halign(gtk4::Align::Center);
    col.append(&logo);

    let title = GtkBox::new(Orientation::Horizontal, 10);
    title.set_halign(gtk4::Align::Center);
    title.append(&label("Starbish", "hero-title"));
    title.append(&label("Browser", "hero-title accent"));
    col.append(&title);

    let tag = label("Sesión amnésica, escudo anti-rastreo y buscador Starbish.", "hero-tag");
    tag.set_halign(gtk4::Align::Center);
    col.append(&tag);

    // Buscador grande
    let search_row = GtkBox::new(Orientation::Horizontal, 10);
    search_row.add_css_class("big-search");
    search_row.set_size_request(660, -1);
    search_row.set_halign(gtk4::Align::Center);
    search_row.append(&icons::image("search", 19));
    let entry = Entry::new();
    entry.set_placeholder_text(Some("Busca en Starbish…"));
    entry.set_hexpand(true);
    search_row.append(&entry);
    let go = Button::with_label("Buscar");
    go.add_css_class("primary");
    search_row.append(&go);
    col.append(&search_row);
    {
        let a = app.clone();
        let t = tab.clone();
        let e = entry.clone();
        go.connect_clicked(move |_| {
            let q = e.text().to_string();
            if !q.trim().is_empty() {
                a.navigate(&t, &url::search_url(&q, 1, "all", ""));
            }
        });
        let a = app.clone();
        let t = tab.clone();
        entry.connect_activate(move |e| {
            let q = e.text().to_string();
            if !q.trim().is_empty() {
                a.navigate(&t, &url::search_url(&q, 1, "all", ""));
            }
        });
    }

    // Accesos rápidos
    let quick = GtkBox::new(Orientation::Horizontal, 12);
    quick.set_halign(gtk4::Align::Center);
    for (icon, name, target) in [
        ("globe", "BBC Mundo", "https://www.bbc.com/mundo"),
        ("book", "Wikipedia", "https://es.wikipedia.org"),
        ("code", "GitHub", "https://github.com"),
        ("play", "YouTube", "https://www.youtube.com"),
    ] {
        let card = Button::new();
        card.add_css_class("quick-card");
        let inner = GtkBox::new(Orientation::Vertical, 10);
        inner.set_halign(gtk4::Align::Center);
        let qicon = GtkBox::new(Orientation::Horizontal, 0);
        qicon.add_css_class("qicon");
        qicon.set_halign(gtk4::Align::Center);
        qicon.append(&icons::image(icon, 22));
        inner.append(&qicon);
        let l = label(name, "");
        l.set_halign(gtk4::Align::Center);
        inner.append(&l);
        card.set_child(Some(&inner));
        let a = app.clone();
        let t = tab.clone();
        card.connect_clicked(move |_| a.navigate(&t, target));
        quick.append(&card);
    }
    col.append(&quick);

    // Pilares
    let pillars = GtkBox::new(Orientation::Horizontal, 12);
    pillars.set_halign(gtk4::Align::Center);
    for (icon, title, body) in [
        ("identity", "Amnésico", "Nada se guarda al cerrar: ni historial, ni cookies, ni caché."),
        ("shield", "Escudo activo", "Anuncios y rastreadores bloqueados en cada página."),
        ("lock", "Privacidad real", "Sesión efímera, ITP y permisos que nunca se conceden en silencio."),
    ] {
        let card = GtkBox::new(Orientation::Horizontal, 13);
        card.add_css_class("pillar");
        card.set_size_request(252, -1);
        card.set_hexpand(false);
        let picon = GtkBox::new(Orientation::Horizontal, 0);
        picon.add_css_class("qicon");
        picon.set_valign(gtk4::Align::Start);
        picon.append(&icons::image(icon, 19));
        card.append(&picon);
        let texts = GtkBox::new(Orientation::Vertical, 3);
        texts.set_hexpand(false);
        texts.set_size_request(176, -1);
        texts.append(&label(title, "pillar-title"));
        let b = label(body, "pillar-body");
        b.set_wrap(true);
        b.set_max_width_chars(24);
        b.set_width_chars(24);
        texts.append(&b);
        card.append(&texts);
        pillars.append(&card);
    }
    pillars.set_homogeneous(true);
    col.append(&centered(&pillars, 780));

    let foot = label("Sin historial · Sin telemetría · Buscador Starbish", "footer-note");
    foot.set_halign(gtk4::Align::Center);
    col.append(&foot);

    col.set_size_request(820, -1);
    col.set_hexpand(false);
    root.append(&col);
    root
}

// --------------------------------------------------------------- resultados

struct SearchParams {
    q: String,
    kind: SearchKind,
    freshness: String,
    page: u32,
}

fn parse_search_url(url: &str) -> SearchParams {
    let mut p = SearchParams { q: String::new(), kind: SearchKind::All, freshness: String::new(), page: 1 };
    if let Ok(parsed) = ::url::Url::parse(url) {
        for (k, v) in parsed.query_pairs() {
            match k.as_ref() {
                "q" => p.q = v.to_string(),
                "type" => p.kind = SearchKind::from_str(&v),
                "fresh" => p.freshness = v.to_string(),
                "page" => p.page = v.parse().unwrap_or(1),
                _ => {}
            }
        }
    }
    p
}

fn highlighted_label(query: &str, text: &str, class: &str) -> gtk4::Label {
    let parts = crate::search::highlight_parts(query, text);
    let markup: String = parts
        .iter()
        .map(|(t, m)| {
            let esc = gtk4::glib::markup_escape_text(t);
            if *m {
                format!("<span background=\"#1d3a66\" foreground=\"#ffffff\"><b>{esc}</b></span>")
            } else {
                esc.to_string()
            }
        })
        .collect();
    let l = gtk4::Label::new(None);
    l.set_markup(&markup);
    if !class.is_empty() { l.add_css_class(class); }
    l.set_xalign(0.0);
    l.set_wrap(true);
    l.set_max_width_chars(88);
    l
}

fn load_thumb(url: &str, picture: &Picture) {
    if url.is_empty() { return; }
    // Bing sirve las miniaturas desde tsN.mm.bing.net y th.bing.com con la
    // misma ruta; th.bing.com responde mejor y acepta tamaño pedido.
    let mut url = url.to_string();
    for n in 1..=4 {
        url = url.replace(&format!("ts{n}.mm.bing.net"), "th.bing.com");
    }
    if url.contains("th.bing.com/th?") && !url.contains("&w=") {
        url.push_str("&w=432&h=280&c=7");
    }
    let (tx, rx) = async_channel::bounded::<Vec<u8>>(1);
    std::thread::spawn(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
                .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
            .timeout_global(Some(std::time::Duration::from_secs(8)))
            .http_status_as_error(false)
            .build()
            .into();
        if let Ok(mut resp) = agent.get(&url).header("User-Agent", crate::search::BING_UA).call() {
            if let Ok(bytes) = resp.body_mut().read_to_vec() {
                let _ = tx.send_blocking(bytes);
            }
        }
    });
    let pic = picture.clone();
    gtk4::glib::MainContext::default().spawn_local(async move {
        if let Ok(bytes) = rx.recv().await {
            if let Ok(tex) = gtk4::gdk::Texture::from_bytes(&gtk4::glib::Bytes::from(&bytes)) {
                pic.set_paintable(Some(&tex));
            }
        }
    });
}

fn build_search(app: &Rc<App>, tab: &Rc<Tab>, url: &str) -> GtkBox {
    let params = parse_search_url(url);
    let root = page_root();

    // Cabecera con marca + buscador
    let head = GtkBox::new(Orientation::Vertical, 0);
    head.add_css_class("search-head");
    let head_row = GtkBox::new(Orientation::Horizontal, 16);
    head_row.append(&icons::brand_image(34));
    head_row.append(&label("Starbish", "brand-word"));
    let search_row = GtkBox::new(Orientation::Horizontal, 10);
    search_row.add_css_class("big-search");
    search_row.set_size_request(620, 46);
    search_row.set_halign(gtk4::Align::Start);
    let entry = Entry::new();
    entry.set_text(&params.q);
    entry.set_hexpand(true);
    search_row.append(&entry);
    let go = Button::with_label("Buscar");
    go.add_css_class("primary");
    search_row.append(&go);
    head_row.append(&search_row);
    head.append(&head_row);
    {
        let a = app.clone();
        let t = tab.clone();
        let e = entry.clone();
        let kind = params.kind;
        let fresh = params.freshness.clone();
        go.connect_clicked(move |_| {
            let q = e.text().to_string();
            if !q.trim().is_empty() {
                a.navigate(&t, &url::search_url(&q, 1, kind.as_str(), &fresh));
            }
        });
        let a = app.clone();
        let t = tab.clone();
        let kind = params.kind;
        let fresh = params.freshness.clone();
        entry.connect_activate(move |e| {
            let q = e.text().to_string();
            if !q.trim().is_empty() {
                a.navigate(&t, &url::search_url(&q, 1, kind.as_str(), &fresh));
            }
        });
    }

    // Pestañas de sección
    let kinds = GtkBox::new(Orientation::Horizontal, 4);
    kinds.set_margin_start(50);
    for (kind, name) in [
        (SearchKind::All, "Todo"),
        (SearchKind::Images, "Imágenes"),
        (SearchKind::News, "Noticias"),
        (SearchKind::Videos, "Videos"),
    ] {
        let b = Button::with_label(name);
        b.add_css_class("kind-tab");
        if kind == params.kind { b.add_css_class("active"); }
        let a = app.clone();
        let t = tab.clone();
        let q = params.q.clone();
        let fresh = params.freshness.clone();
        b.connect_clicked(move |_| {
            a.navigate(&t, &url::search_url(&q, 1, kind.as_str(), &fresh));
        });
        kinds.append(&b);
    }
    head.append(&kinds);
    root.append(&head);

    let body = GtkBox::new(Orientation::Vertical, 14);
    body.set_margin_top(18);
    body.set_margin_bottom(30);
    body.set_margin_start(74);
    body.set_margin_end(40);
    body.set_size_request(760, -1);
    body.set_halign(gtk4::Align::Start);
    root.append(&body);

    // Filtros de tiempo (videos no los usa, como en la 1.7)
    if params.kind != SearchKind::Videos {
        let filters = GtkBox::new(Orientation::Horizontal, 8);
        for (value, name) in [
            ("", "Cualquier momento"),
            ("day", "Últimas 24 horas"),
            ("week", "Última semana"),
            ("month", "Último mes"),
        ] {
            let b = Button::with_label(name);
            b.add_css_class("chip");
            if params.freshness == value { b.add_css_class("active"); }
            let a = app.clone();
            let t = tab.clone();
            let q = params.q.clone();
            let kind = params.kind;
            b.connect_clicked(move |_| {
                a.navigate(&t, &url::search_url(&q, 1, kind.as_str(), value));
            });
            filters.append(&b);
        }
        body.append(&filters);
    }

    if params.q.trim().is_empty() {
        body.append(&label("Escribe algo pa' buscar en Starbish.", "muted"));
        return root;
    }

    // Estado de carga
    let loading = GtkBox::new(Orientation::Horizontal, 12);
    let spinner = Spinner::new();
    spinner.start();
    loading.append(&spinner);
    loading.append(&label(&format!("Buscando «{}»…", params.q), "muted"));
    body.append(&loading);

    let engine = app.search_engine.clone();
    let cookie = app.rewards_cookie_header();
    let rewards = app.rewards_active();
    let q = params.q.clone();
    let (page_no, kind, fresh) = (params.page, params.kind, params.freshness.clone());
    let fresh_thread = fresh.clone();
    let (tx, rx) = async_channel::bounded::<Result<SearchPage, String>>(1);
    std::thread::spawn(move || {
        let result = engine.fetch(&q, page_no, kind, &fresh_thread, cookie.as_deref(), rewards);
        let _ = tx.send_blocking(result);
    });

    let a = app.clone();
    let t = tab.clone();
    let body2 = body.clone();
    let loading2 = loading.clone();
    let params_q = params.q.clone();
    gtk4::glib::MainContext::default().spawn_local(async move {
        let result = rx.recv().await;
        // Si la pestaña ya navegó a otra cosa, no pintar encima
        if !t.url().starts_with("starbish://search") {
            return;
        }
        body2.remove(&loading2);
        match result {
            Ok(Ok(page)) => render_results(&a, &t, &body2, &params_q, kind, &fresh, page_no, &page),
            Ok(Err(e)) => {
                let card = GtkBox::new(Orientation::Vertical, 10);
                card.add_css_class("featured-card");
                card.append(&label("No se pudo buscar ahora mismo", "card-title"));
                let msg = label(
                    &format!("El motor no respondió ({e}). Starbish no inventa resultados: reintenta en un momento."),
                    "muted small",
                );
                msg.set_wrap(true);
                card.append(&msg);
                let retry = Button::with_label("Reintentar");
                retry.add_css_class("primary");
                retry.set_halign(gtk4::Align::Start);
                let a2 = a.clone();
                let t2 = t.clone();
                let q2 = params_q.clone();
                let fresh2 = fresh.clone();
                retry.connect_clicked(move |_| {
                    a2.navigate(&t2, &url::search_url(&q2, page_no, kind.as_str(), &fresh2));
                });
                card.append(&retry);
                body2.append(&card);
            }
            Err(_) => {}
        }
    });
    root
}

fn render_results(
    app: &Rc<App>,
    tab: &Rc<Tab>,
    body: &GtkBox,
    query: &str,
    kind: SearchKind,
    freshness: &str,
    page_no: u32,
    page: &SearchPage,
) {
    if !page.count.is_empty() || page_no > 1 {
        body.append(&label(
            &format!("{} · página {page_no}", if page.count.is_empty() { "Resultados".to_string() } else { page.count.clone() }),
            "dim small",
        ));
    }
    if !page.did_you_mean.is_empty() && page.did_you_mean.to_lowercase() != query.to_lowercase() {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.append(&label("Quisiste decir:", "muted small"));
        let b = Button::with_label(&page.did_you_mean);
        b.add_css_class("chip");
        let a = app.clone();
        let t = tab.clone();
        let q = page.did_you_mean.clone();
        let fresh = freshness.to_string();
        b.connect_clicked(move |_| a.navigate(&t, &url::search_url(&q, 1, kind.as_str(), &fresh)));
        row.append(&b);
        body.append(&row);
    }
    if let Some(f) = &page.featured {
        let card = GtkBox::new(Orientation::Vertical, 8);
        card.add_css_class("featured-card");
        if !f.title.is_empty() {
            card.append(&label(&f.title, "card-title"));
        }
        let text = label(&f.text, "muted");
        text.set_wrap(true);
        text.set_max_width_chars(88);
        card.append(&text);
        if !f.url.is_empty() {
            let b = Button::with_label("Abrir fuente");
            b.add_css_class("ghost");
            b.set_halign(gtk4::Align::Start);
            let a = app.clone();
            let t = tab.clone();
            let u = f.url.clone();
            b.connect_clicked(move |_| a.navigate(&t, &u));
            card.append(&b);
        }
        body.append(&card);
    }

    if page.total() == 0 {
        let card = GtkBox::new(Orientation::Vertical, 8);
        card.add_css_class("featured-card");
        card.append(&label("Sin resultados", "card-title"));
        let msg = label("El motor no devolvió resultados pa' esta búsqueda. Prueba con otras palabras.", "muted small");
        msg.set_wrap(true);
        card.append(&msg);
        body.append(&card);
    }

    match kind {
        SearchKind::All => {
            for r in &page.results {
                let item = GtkBox::new(Orientation::Vertical, 3);
                let head = GtkBox::new(Orientation::Horizontal, 10);
                let badge = label(
                    &r.domain.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
                    "domain-badge",
                );
                badge.set_halign(gtk4::Align::Center);
                badge.set_valign(gtk4::Align::Center);
                head.append(&badge);
                let texts = GtkBox::new(Orientation::Vertical, 0);
                texts.append(&label(&r.domain, "result-domain"));
                let disp = label(&r.display, "result-url");
                disp.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                disp.set_max_width_chars(80);
                texts.append(&disp);
                head.append(&texts);
                item.append(&head);

                let title_btn = Button::new();
                title_btn.add_css_class("result-title");
                title_btn.set_halign(gtk4::Align::Start);
                let tl = highlighted_label(query, &r.title, "");
                title_btn.set_child(Some(&tl));
                {
                    let a = app.clone();
                    let t = tab.clone();
                    let u = r.url.clone();
                    title_btn.connect_clicked(move |_| a.navigate(&t, &u));
                    let gesture = gtk4::GestureClick::new();
                    gesture.set_button(2);
                    let a = app.clone();
                    let u = r.url.clone();
                    gesture.connect_pressed(move |_, _, _, _| { a.open_tab(&u, false); });
                    title_btn.add_controller(gesture);
                }
                item.append(&title_btn);

                let snippet = if r.date.is_empty() {
                    r.snippet.clone()
                } else {
                    format!("{} · {}", r.date, r.snippet)
                };
                item.append(&highlighted_label(query, &snippet, "result-snippet"));

                if !r.sitelinks.is_empty() {
                    let links = GtkBox::new(Orientation::Horizontal, 8);
                    for (title, u) in &r.sitelinks {
                        let b = Button::with_label(title);
                        b.add_css_class("chip");
                        let a = app.clone();
                        let t = tab.clone();
                        let u = u.clone();
                        b.connect_clicked(move |_| a.navigate(&t, &u));
                        links.append(&b);
                    }
                    item.append(&links);
                }
                body.append(&item);
            }
        }
        SearchKind::Images => {
            let grid = gtk4::Grid::new();
            grid.set_column_spacing(12);
            grid.set_row_spacing(12);
            for (i, img) in page.images.iter().enumerate() {
                let card = Button::new();
                card.add_css_class("image-card");
                let inner = GtkBox::new(Orientation::Vertical, 6);
                let pic = Picture::new();
                pic.set_size_request(216, 140);
                pic.set_content_fit(gtk4::ContentFit::Cover);
                load_thumb(&img.thumb, &pic);
                inner.append(&pic);
                let title = label(if img.title.is_empty() { &img.domain } else { &img.title }, "small");
                title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                title.set_max_width_chars(28);
                inner.append(&title);
                inner.append(&label(&img.domain, "dim tiny"));
                card.set_child(Some(&inner));
                card.set_tooltip_text(Some(&img.source_url));
                let a = app.clone();
                let t = tab.clone();
                let u = img.source_url.clone();
                card.connect_clicked(move |_| a.navigate(&t, &u));
                grid.attach(&card, (i % 3) as i32, (i / 3) as i32, 1, 1);
            }
            body.append(&grid);
        }
        SearchKind::News => {
            for n in &page.news {
                let card = GtkBox::new(Orientation::Horizontal, 14);
                card.add_css_class("news-card");
                if !n.thumb.is_empty() {
                    let pic = Picture::new();
                    pic.set_size_request(120, 84);
                    pic.set_content_fit(gtk4::ContentFit::Cover);
                    load_thumb(&n.thumb, &pic);
                    card.append(&pic);
                }
                let texts = GtkBox::new(Orientation::Vertical, 4);
                texts.set_hexpand(true);
                texts.append(&label(
                    &format!("{}{}", n.source, if n.date.is_empty() { String::new() } else { format!(" · {}", n.date) }),
                    "dim small",
                ));
                let title_btn = Button::new();
                title_btn.add_css_class("result-title");
                title_btn.set_halign(gtk4::Align::Start);
                title_btn.set_child(Some(&highlighted_label(query, &n.title, "")));
                let a = app.clone();
                let t = tab.clone();
                let u = n.url.clone();
                title_btn.connect_clicked(move |_| a.navigate(&t, &u));
                texts.append(&title_btn);
                texts.append(&highlighted_label(query, &n.snippet, "result-snippet"));
                card.append(&texts);
                body.append(&card);
            }
        }
        SearchKind::Videos => {
            for v in &page.videos {
                let card = GtkBox::new(Orientation::Horizontal, 14);
                card.add_css_class("news-card");
                let pic = Picture::new();
                pic.set_size_request(168, 96);
                pic.set_content_fit(gtk4::ContentFit::Cover);
                load_thumb(&v.thumb, &pic);
                card.append(&pic);
                let texts = GtkBox::new(Orientation::Vertical, 4);
                texts.set_hexpand(true);
                let meta = [v.duration.as_str(), v.source.as_str(), v.channel.as_str(), v.views.as_str(), v.date.as_str()]
                    .iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
                texts.append(&label(&meta, "dim small"));
                let title_btn = Button::new();
                title_btn.add_css_class("result-title");
                title_btn.set_halign(gtk4::Align::Start);
                title_btn.set_child(Some(&highlighted_label(query, &v.title, "")));
                let a = app.clone();
                let t = tab.clone();
                let u = v.url.clone();
                title_btn.connect_clicked(move |_| a.navigate(&t, &u));
                texts.append(&title_btn);
                texts.append(&label(&v.domain, "result-url"));
                card.append(&texts);
                body.append(&card);
            }
        }
    }

    if !page.related.is_empty() {
        body.append(&label("Búsquedas relacionadas", "card-title"));
        let row = GtkBox::new(Orientation::Horizontal, 8);
        for rel in &page.related {
            let b = Button::with_label(rel);
            b.add_css_class("chip");
            let a = app.clone();
            let t = tab.clone();
            let q = rel.clone();
            let fresh = freshness.to_string();
            b.connect_clicked(move |_| a.navigate(&t, &url::search_url(&q, 1, kind.as_str(), &fresh)));
            row.append(&b);
        }
        body.append(&row);
    }

    // Paginación
    let pager = GtkBox::new(Orientation::Horizontal, 10);
    pager.set_halign(gtk4::Align::Center);
    pager.set_margin_top(10);
    if page_no > 1 {
        let prev = Button::with_label("← Anterior");
        prev.add_css_class("ghost");
        let a = app.clone();
        let t = tab.clone();
        let q = query.to_string();
        let fresh = freshness.to_string();
        prev.connect_clicked(move |_| {
            a.navigate(&t, &url::search_url(&q, page_no - 1, kind.as_str(), &fresh));
        });
        pager.append(&prev);
    }
    pager.append(&label(&format!("Página {page_no}"), "muted small"));
    if page.total() > 0 {
        let next = Button::with_label("Siguiente →");
        next.add_css_class("ghost");
        let a = app.clone();
        let t = tab.clone();
        let q = query.to_string();
        let fresh = freshness.to_string();
        next.connect_clicked(move |_| {
            a.navigate(&t, &url::search_url(&q, page_no + 1, kind.as_str(), &fresh));
        });
        pager.append(&next);
    }
    body.append(&pager);
    let foot = label("Buscador Starbish · resultados de Bing", "footer-note");
    foot.set_halign(gtk4::Align::Center);
    body.append(&foot);
}

// ------------------------------------------------- ajustes/marcadores/etc

fn shell(app: &Rc<App>, tab: &Rc<Tab>, active: &str, eyebrow: &str, title: &str, lede: &str) -> (GtkBox, GtkBox) {
    let root = page_root();
    let layout = GtkBox::new(Orientation::Horizontal, 0);
    layout.set_vexpand(true);

    let sidebar = GtkBox::new(Orientation::Vertical, 6);
    sidebar.add_css_class("sidebar");
    let brand_row = GtkBox::new(Orientation::Horizontal, 10);
    brand_row.append(&icons::brand_image(30));
    let brand_texts = GtkBox::new(Orientation::Vertical, 0);
    brand_texts.append(&label("Starbish", "brand-word"));
    brand_texts.append(&label("NAVEGADOR PRIVADO", "dim tiny"));
    brand_row.append(&brand_texts);
    sidebar.append(&brand_row);
    let spacer = GtkBox::new(Orientation::Vertical, 0);
    spacer.set_size_request(-1, 18);
    sidebar.append(&spacer);
    for (icon, name, target) in [
        ("home", "Inicio", "starbish://newtab"),
        ("sliders", "Ajustes", "starbish://settings"),
        ("star", "Marcadores", "starbish://bookmarks"),
        ("keyboard", "Atajos", "starbish://shortcuts"),
    ] {
        let row = GtkBox::new(Orientation::Horizontal, 10);
        row.append(&icons::image(icon, 17));
        row.append(&label(name, ""));
        let b = Button::new();
        b.set_child(Some(&row));
        b.add_css_class("side-row");
        if name == active { b.add_css_class("active"); }
        let a = app.clone();
        let t = tab.clone();
        b.connect_clicked(move |_| a.navigate(&t, target));
        sidebar.append(&b);
    }
    let grow = GtkBox::new(Orientation::Vertical, 0);
    grow.set_vexpand(true);
    sidebar.append(&grow);
    sidebar.append(&label("Sesión amnésica · sin historial", "dim tiny"));
    sidebar.append(&label(&format!("Versión {VERSION} · Rust"), "dim tiny"));
    layout.append(&sidebar);

    let main = GtkBox::new(Orientation::Vertical, 16);
    main.set_margin_top(34);
    main.set_margin_bottom(34);
    main.set_margin_start(44);
    main.set_margin_end(44);
    main.set_size_request(780, -1);
    main.set_hexpand(true);
    main.append(&label(eyebrow, "eyebrow"));
    main.append(&label(title, "page-title"));
    let lede_label = label(lede, "muted");
    lede_label.set_wrap(true);
    lede_label.set_max_width_chars(86);
    main.append(&lede_label);
    layout.append(&main);
    root.append(&layout);
    (root, main)
}

fn card(title: &str, desc: &str) -> GtkBox {
    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("card");
    card.append(&label(title, "card-title"));
    if !desc.is_empty() {
        let d = label(desc, "row-desc");
        d.set_wrap(true);
        d.set_max_width_chars(88);
        card.append(&d);
    }
    card
}

fn switch_row(app: &Rc<App>, title: &str, desc: &str, initial: bool, kind: u8) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 12);
    let texts = GtkBox::new(Orientation::Vertical, 2);
    texts.set_hexpand(true);
    texts.append(&label(title, "row-title"));
    let d = label(desc, "row-desc");
    d.set_wrap(true);
    d.set_max_width_chars(72);
    texts.append(&d);
    row.append(&texts);
    let sw = Switch::new();
    sw.set_active(initial);
    sw.set_valign(gtk4::Align::Center);
    let a = app.clone();
    sw.connect_state_set(move |_, state| {
        match kind {
            0 => a.set_shield_enabled(state),
            1 => {
                a.update_settings(|s| s.bookmarks_bar = state);
                a.refresh_bookmarks_bar();
                a.toast("Guardado");
            }
            _ => {
                // Rewards: activar sin sesión abre el login; apagar
                // conserva la sesión hasta borrarla explícitamente.
                if state {
                    a.rewards_login();
                } else {
                    a.update_settings(|s| s.rewards_enabled = false);
                    a.refresh_rewards_state();
                    a.toast("Modo Rewards apagado");
                    a.refresh_current_internal();
                }
            }
        }
        gtk4::glib::Propagation::Proceed
    });
    row.append(&sw);
    row
}

fn build_settings(app: &Rc<App>, tab: &Rc<Tab>, _rewards_anchor: bool) -> GtkBox {
    let settings = app.settings();
    let (root, main) = shell(
        app, tab, "Ajustes", "STARBISH · CONFIGURACIÓN", "Ajustes",
        "Todo lo que Starbish guarda de ti cabe en esta página: tus marcadores y estos ajustes. El resto se olvida al cerrar.",
    );

    // General
    let general = card("General", "Lo básico de cada sesión. Todo se guarda al momento, solo en este equipo.");
    let home_row = GtkBox::new(Orientation::Horizontal, 12);
    let texts = GtkBox::new(Orientation::Vertical, 2);
    texts.set_hexpand(true);
    texts.append(&label("Página de inicio", "row-title"));
    texts.append(&label("Lo que se abre con Alt+Home y en cada pestaña nueva.", "row-desc"));
    home_row.append(&texts);
    let home_drop = gtk4::DropDown::from_strings(&["Inicio Starbish", "Buscador Starbish", "Dirección personalizada"]);
    let home_idx = match settings.home_page.as_str() {
        "starbish://newtab" => 0,
        "starbish://search" => 1,
        _ => 2,
    };
    home_drop.set_selected(home_idx);
    home_drop.add_css_class("field");
    {
        let a = app.clone();
        home_drop.connect_selected_notify(move |d| {
            match d.selected() {
                0 => a.update_settings(|s| s.home_page = "starbish://newtab".to_string()),
                1 => a.update_settings(|s| s.home_page = "starbish://search".to_string()),
                _ => return,
            }
            a.toast("Guardado");
        });
    }
    home_row.append(&home_drop);
    general.append(&home_row);

    let custom_row = GtkBox::new(Orientation::Horizontal, 12);
    let texts = GtkBox::new(Orientation::Vertical, 2);
    texts.set_hexpand(true);
    texts.append(&label("Dirección personalizada", "row-title"));
    texts.append(&label("Solo HTTPS. Se guarda cuando pulses Guardar.", "row-desc"));
    custom_row.append(&texts);
    let custom_entry = Entry::new();
    custom_entry.set_placeholder_text(Some("https://ejemplo.com"));
    if home_idx == 2 {
        custom_entry.set_text(&settings.home_page);
    }
    custom_entry.add_css_class("field");
    custom_entry.set_size_request(240, -1);
    custom_row.append(&custom_entry);
    let save_home = Button::with_label("Guardar");
    save_home.add_css_class("primary");
    {
        let a = app.clone();
        let e = custom_entry.clone();
        save_home.connect_clicked(move |_| {
            let value = e.text().to_string();
            let clean = store::clean_home_page(&value);
            if clean.starts_with("https://") || clean.starts_with("http://") {
                a.update_settings(|s| s.home_page = clean);
                a.toast("Página de inicio guardada");
            } else {
                a.toast("Esa dirección no es válida: usa https://…");
            }
        });
    }
    custom_row.append(&save_home);
    general.append(&custom_row);

    let zoom_row = GtkBox::new(Orientation::Horizontal, 12);
    let texts = GtkBox::new(Orientation::Vertical, 2);
    texts.set_hexpand(true);
    texts.append(&label("Zoom por defecto", "row-title"));
    texts.append(&label("Tamaño inicial de las páginas. Ctrl++ y Ctrl+- ajustan la pestaña actual.", "row-desc"));
    zoom_row.append(&texts);
    let zoom_labels = ["50 %", "75 %", "90 %", "100 %", "110 %", "125 %", "150 %", "175 %", "200 %"];
    let zoom_values = [0.5, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];
    let zoom_drop = gtk4::DropDown::from_strings(&zoom_labels);
    let zidx = zoom_values.iter().position(|z| (*z - settings.default_zoom).abs() < 0.01).unwrap_or(3);
    zoom_drop.set_selected(zidx as u32);
    zoom_drop.add_css_class("field");
    {
        let a = app.clone();
        zoom_drop.connect_selected_notify(move |d| {
            if let Some(z) = zoom_values.get(d.selected() as usize) {
                let z = *z;
                a.update_settings(|s| s.default_zoom = z);
                a.toast("Guardado");
            }
        });
    }
    zoom_row.append(&zoom_drop);
    general.append(&zoom_row);
    general.append(&switch_row(app, "Barra de marcadores", "Muestra tus marcadores bajo la barra de direcciones. También con Ctrl+Shift+B.", settings.bookmarks_bar, 1));
    main.append(&general);

    // Escudo
    let shield_card = card("Escudo", "Bloquea anuncios y rastreadores antes de que carguen. Sin excepciones pagadas: las listas son EasyList y EasyPrivacy, compiladas en el filtro de contenido de WebKit.");
    shield_card.append(&switch_row(app, "Escudo encendido", "Puedes pausarlo por sitio desde el panel del escudo, solo pa' esta sesión.", settings.shield_enabled, 0));
    let stats = app.stats.borrow().clone();
    shield_card.append(&label(
        &format!("En esta sesión: {} bloqueados ({} anuncios · {} rastreo) · {} reglas cargadas",
            stats.total, stats.ads, stats.trackers, app.shield.lock().map(|s| s.rule_count()).unwrap_or(0)),
        "muted small",
    ));
    main.append(&shield_card);

    // Buscador
    let search_card = card("Buscador", "El buscador es Starbish: la página de resultados vive en starbish://search y nunca sales a bing.com. Bing solo actúa como motor por detrás y recibe tu búsqueda con tu IP; sin historial y sin cuenta, salvo que actives Rewards.");
    search_card.append(&label("Buscador fijo: Starbish (motor Bing)", "row-title"));
    main.append(&search_card);

    // Rewards
    let rewards_card = card("Microsoft Rewards",
        "Opcional y apagado por defecto. Microsoft da puntos por buscar en Bing con tu cuenta iniciada. Si activas este modo e inicias sesión, tus búsquedas en Starbish van asociadas a tu cuenta Microsoft pa' sumar puntos, y la página de resultados sigue siendo Starbish. El intercambio es claro: recompensa o anonimato, las dos no van juntas. El resto de tu navegación sigue amnésica y la sesión de Microsoft vive aislada en su propio contexto; Starbish nunca ve tu contraseña: el login ocurre en la página real de Microsoft.");
    let status_row = GtkBox::new(Orientation::Horizontal, 12);
    let texts = GtkBox::new(Orientation::Vertical, 2);
    texts.set_hexpand(true);
    texts.append(&label("Modo Rewards", "row-title"));
    texts.append(&label("Sin activarlo, cero cambios: búsqueda anónima como siempre y ningún punto se acredita.", "row-desc"));
    status_row.append(&texts);
    let status = label(&app.rewards_status_text(), "chip");
    status.set_valign(gtk4::Align::Center);
    status_row.append(&status);
    rewards_card.append(&status_row);
    rewards_card.append(&switch_row(app, "Activar modo Rewards", "Al activarlo se abre el inicio de sesión de Microsoft en una pestaña aislada.", settings.rewards_enabled, 2));
    let rewards_actions = GtkBox::new(Orientation::Horizontal, 8);
    let login = Button::with_label("Iniciar sesión en Microsoft");
    login.add_css_class("primary");
    {
        let a = app.clone();
        login.connect_clicked(move |_| a.rewards_login());
    }
    rewards_actions.append(&login);
    if app.rewards_signed.get() {
        let open = Button::with_label("Abrir Microsoft Rewards");
        open.add_css_class("ghost");
        let a = app.clone();
        open.connect_clicked(move |_| a.rewards_open());
        rewards_actions.append(&open);
        let logout = Button::with_label("Cerrar sesión y borrar");
        logout.add_css_class("ghost");
        logout.add_css_class("danger");
        let a = app.clone();
        logout.connect_clicked(move |_| a.rewards_logout());
        rewards_actions.append(&logout);
    }
    rewards_card.append(&rewards_actions);
    let note = label("Borrar datos de la sesión también cierra y borra esta sesión Rewards. Nueva Identidad no la toca. Cerrar sesión y borrar elimina su contexto completo y apaga el modo; los puntos ya ganados quedan en tu cuenta.", "row-desc");
    note.set_wrap(true);
    note.set_max_width_chars(88);
    rewards_card.append(&note);
    main.append(&rewards_card);

    // Privacidad
    let privacy = card("Privacidad", "Starbish es amnésico: la sesión se olvida al cerrar. Esto es exactamente lo que queda y lo que no.");
    let cols = GtkBox::new(Orientation::Horizontal, 12);
    let saved = GtkBox::new(Orientation::Vertical, 6);
    saved.add_css_class("stat-card");
    saved.set_hexpand(true);
    saved.append(&label("✓ Se guarda", "row-title"));
    for item in ["Tus marcadores", "Tus ajustes de esta página", "Tu sesión Microsoft Rewards, solo si activas el modo"] {
        saved.append(&label(&format!("• {item}"), "muted small"));
    }
    let not_saved = GtkBox::new(Orientation::Vertical, 6);
    not_saved.add_css_class("stat-card");
    not_saved.set_hexpand(true);
    not_saved.append(&label("✕ No se guarda", "row-title"));
    for item in ["Historial de navegación (no existe)", "Cookies y datos de sitios al cerrar (excepto Rewards)", "Caché de páginas ni contraseñas"] {
        not_saved.append(&label(&format!("• {item}"), "muted small"));
    }
    cols.append(&saved);
    cols.append(&not_saved);
    privacy.append(&cols);
    let actions = GtkBox::new(Orientation::Horizontal, 8);
    let clear = Button::with_label("Borrar datos de la sesión");
    clear.add_css_class("ghost");
    {
        let a = app.clone();
        clear.connect_clicked(move |_| a.confirm_clear_data());
    }
    actions.append(&clear);
    let identity = Button::with_label("Nueva Identidad");
    identity.add_css_class("ghost");
    {
        let a = app.clone();
        identity.connect_clicked(move |_| a.confirm_new_identity());
    }
    actions.append(&identity);
    privacy.append(&actions);
    main.append(&privacy);

    // Acerca
    let about = card("Acerca de Starbish", &format!("Starbish Browser {VERSION} — navegador de privacidad en Rust (GTK4 + WebKitGTK). Sesión amnésica, escudo anti-rastreo y buscador Starbish. Licencia GPL-3.0."));
    main.append(&about);
    root
}

fn build_bookmarks(app: &Rc<App>, tab: &Rc<Tab>) -> GtkBox {
    let (root, main) = shell(
        app, tab, "Marcadores", "STARBISH · MARCADORES", "Marcadores",
        "Lo único que Starbish recuerda de tu navegación, porque tú lo guardaste. Ctrl+D guarda la página actual.",
    );
    let search_entry = Entry::new();
    search_entry.set_placeholder_text(Some("Buscar en marcadores…"));
    search_entry.add_css_class("field");
    main.append(&search_entry);
    let list_box = GtkBox::new(Orientation::Vertical, 8);
    main.append(&list_box);

    let render = {
        let app = app.clone();
        let tab = tab.clone();
        let list_box = list_box.clone();
        Rc::new(move |query: &str| {
            while let Some(child) = list_box.first_child() {
                list_box.remove(&child);
            }
            let items = store::search_bookmarks(&app.bookmarks(), query);
            list_box.append(&label(&format!("{} marcadores", items.len()), "dim small"));
            if items.is_empty() {
                let empty = card("Sin marcadores todavía", "Pulsa la estrella o Ctrl+D en una página pa' guardarla aquí.");
                list_box.append(&empty);
                return;
            }
            for bm in items {
                let row = GtkBox::new(Orientation::Horizontal, 12);
                row.add_css_class("stat-card");
                let badge = label(
                    &crate::url::domain_of(&bm.url).chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
                    "domain-badge",
                );
                badge.set_valign(gtk4::Align::Center);
                row.append(&badge);
                let texts = GtkBox::new(Orientation::Vertical, 2);
                texts.set_hexpand(true);
                let title_btn = Button::new();
                title_btn.add_css_class("result-title");
                title_btn.set_halign(gtk4::Align::Start);
                let tl = label(&bm.title, "");
                tl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                tl.set_max_width_chars(64);
                title_btn.set_child(Some(&tl));
                {
                    let a = app.clone();
                    let t = tab.clone();
                    let u = bm.url.clone();
                    title_btn.connect_clicked(move |_| a.navigate(&t, &u));
                }
                texts.append(&title_btn);
                let u = label(&bm.url, "result-url");
                u.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                u.set_max_width_chars(76);
                texts.append(&u);
                row.append(&texts);

                let rename = icon_button("sliders", "Renombrar", "icon-btn-sm");
                {
                    let a = app.clone();
                    let url = bm.url.clone();
                    let title = bm.title.clone();
                    rename.connect_clicked(move |_| {
                        let a2 = a.clone();
                        let url2 = url.clone();
                        a.prompt_dialog("Renombrar marcador", "Nuevo nombre:", &title, false, move |text| {
                            if let Some(text) = text {
                                let mut store = a2.store.borrow_mut();
                                store::rename_bookmark(&mut store.bookmarks, &url2, &text);
                                drop(store);
                                a2.save_store();
                                a2.refresh_bookmarks_bar();
                                a2.refresh_current_internal();
                                a2.toast("Marcador renombrado");
                            }
                        });
                    });
                }
                row.append(&rename);
                let delete = icon_button("trash", "Borrar marcador", "icon-btn-sm");
                {
                    let a = app.clone();
                    let url = bm.url.clone();
                    let title = bm.title.clone();
                    delete.connect_clicked(move |_| {
                        let a2 = a.clone();
                        let url2 = url.clone();
                        a.confirm_dialog(
                            "Borrar marcador",
                            &format!("¿Borrar «{title}» de tus marcadores?"),
                            "Borrar",
                            "Cancelar",
                            move |ok| {
                                if ok {
                                    let mut store = a2.store.borrow_mut();
                                    store::remove_bookmark(&mut store.bookmarks, &url2);
                                    drop(store);
                                    a2.save_store();
                                    a2.refresh_bookmarks_bar();
                                    a2.refresh_current_internal();
                                    a2.toast("Marcador borrado");
                                }
                            },
                        );
                    });
                }
                row.append(&delete);
                list_box.append(&row);
            }
        })
    };
    render("");
    {
        let render = render.clone();
        search_entry.connect_changed(move |e| render(&e.text()));
    }
    root
}

fn build_shortcuts(app: &Rc<App>, tab: &Rc<Tab>) -> GtkBox {
    let (root, main) = shell(
        app, tab, "Atajos", "STARBISH · TECLADO", "Atajos de teclado",
        "Todos funcionan de verdad en esta versión. Si un atajo no hace lo que dice aquí, es un bug.",
    );
    for (group, items) in shortcuts::groups() {
        let card = card(group, "");
        for s in items {
            let row = GtkBox::new(Orientation::Horizontal, 12);
            let desc = label(s.description, "");
            desc.set_hexpand(true);
            row.append(&desc);
            row.append(&label(s.keys, "kbd"));
            card.append(&row);
        }
        main.append(&card);
    }
    let note = label(shortcuts::HISTORY_NOTE, "muted small");
    note.set_wrap(true);
    note.set_max_width_chars(88);
    main.append(&note);
    root
}

pub fn build_error(app: &Rc<App>, tab: &Rc<Tab>, url: &str, message: &str) -> gtk4::Widget {
    let root = page_root();
    root.set_valign(gtk4::Align::Center);
    let col = GtkBox::new(Orientation::Vertical, 14);
    col.set_halign(gtk4::Align::Center);
    col.set_margin_top(40);
    col.set_margin_bottom(40);
    let logo = icons::brand_image(72);
    logo.set_halign(gtk4::Align::Center);
    col.append(&logo);
    let title = label("No se pudo cargar la página", "page-title");
    title.set_halign(gtk4::Align::Center);
    col.append(&title);
    let url_label = label(url, "accent small");
    url_label.set_halign(gtk4::Align::Center);
    url_label.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    url_label.set_max_width_chars(80);
    col.append(&url_label);
    let msg = label(message, "muted");
    msg.set_wrap(true);
    msg.set_max_width_chars(72);
    msg.set_halign(gtk4::Align::Center);
    col.append(&msg);
    let actions = GtkBox::new(Orientation::Horizontal, 10);
    actions.set_halign(gtk4::Align::Center);
    let retry = Button::with_label("Reintentar");
    retry.add_css_class("primary");
    {
        let a = app.clone();
        let t = tab.clone();
        let u = url.to_string();
        retry.connect_clicked(move |_| a.navigate(&t, &u));
    }
    actions.append(&retry);
    let home = Button::with_label("Ir al inicio");
    home.add_css_class("ghost");
    {
        let a = app.clone();
        let t = tab.clone();
        home.connect_clicked(move |_| a.navigate(&t, "starbish://newtab"));
    }
    actions.append(&home);
    col.append(&actions);
    root.append(&centered(&col, 720));
    root.upcast()
}
