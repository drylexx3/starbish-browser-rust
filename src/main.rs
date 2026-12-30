//! Starbish Browser en Rust de verdad.
//! UI 100% Rust con GTK4 (widgets nativos, páginas internas nativas,
//! cero HTML/JS propio) y WebKitGTK como motor pa' las páginas web.
//! Ver docs/ARCHITECTURE.md.

mod icons;
mod pages;
mod rewards;
mod search;
mod shield;
mod shortcuts;
mod store;
mod style;
mod url;

use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, Entry, Image, Label, Orientation,
    Overlay, Popover, ProgressBar, Revealer, ScrolledWindow, Spinner, Stack, Switch,
};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use webkit6::prelude::*;

use search::SearchEngine;
use shield::{Shield, ShieldStats};
use store::{Bookmark, Settings, Store};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const APP_ID: &str = "com.starbish.Browser";
const UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Safari/605.1.15 Starbish/1.8";

pub fn label(text: &str, class: &str) -> Label {
    let l = Label::new(Some(text));
    for c in class.split_whitespace() { l.add_css_class(c); }
    l.set_xalign(0.0);
    l
}

pub fn icon_button(icon: &str, tooltip: &str, class: &str) -> Button {
    let b = Button::new();
    b.set_child(Some(&icons::image(icon, 20)));
    b.set_tooltip_text(Some(tooltip));
    b.add_css_class("icon-btn");
    if !class.is_empty() { b.add_css_class(class); }
    b
}

pub fn menu_row(icon: &str, text: &str, shortcut: &str) -> Button {
    let row = GtkBox::new(Orientation::Horizontal, 10);
    row.append(&icons::image(icon, 17));
    let l = label(text, "");
    l.set_hexpand(true);
    row.append(&l);
    if !shortcut.is_empty() {
        let s = label(shortcut, "shortcut");
        s.set_xalign(1.0);
        row.append(&s);
    }
    let b = Button::new();
    b.set_child(Some(&row));
    b.add_css_class("menu-row");
    b
}

fn xdg_dir(var: &str, fallback: &str) -> PathBuf {
    let base = std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(fallback));
    base.join("starbish-browser-rust")
}
fn config_dir() -> PathBuf { xdg_dir("XDG_CONFIG_HOME", ".config") }
fn cache_dir() -> PathBuf { xdg_dir("XDG_CACHE_HOME", ".cache") }
fn data_dir() -> PathBuf { xdg_dir("XDG_DATA_HOME", ".local/share") }
fn downloads_dir() -> PathBuf {
    let d = PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Downloads");
    let _ = std::fs::create_dir_all(&d);
    d
}
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub struct Tab {
    pub id: u64,
    pub page: GtkBox,
    pub content: Stack,
    pub web: webkit6::WebView,
    pub internal: ScrolledWindow,
    pub tab_btn: Button,
    pub title_label: Label,
    pub favicon: Image,
    pub spinner: Spinner,
    pub url: RefCell<String>,
    pub title: RefCell<String>,
    pub pinned: Cell<bool>,
    pub rewards: bool,
    pub zoom: Cell<f64>,
    pub loading: Cell<bool>,
    pub history: RefCell<Vec<String>>,
    pub hist_idx: RefCell<usize>,
    pub counted: RefCell<HashSet<String>>,
    pub manager: webkit6::UserContentManager,
}

impl Tab {
    pub fn url(&self) -> String { self.url.borrow().clone() }
    pub fn title(&self) -> String { self.title.borrow().clone() }
    pub fn is_internal(&self) -> bool { url::is_internal_url(&self.url()) }
}

#[derive(Clone, PartialEq)]
pub enum DlState { Running, Done, Failed, Cancelled }

pub struct DownloadItem {
    pub id: u64,
    pub filename: String,
    pub url: String,
    pub path: PathBuf,
    pub progress: Cell<f64>,
    pub state: RefCell<DlState>,
    pub dl: RefCell<Option<webkit6::Download>>,
}

pub struct App {
    pub window: ApplicationWindow,
    pub gtk_app: Application,
    tabs_box: GtkBox,
    stack: Stack,
    omnibox: Entry,
    security_icon: Image,
    bookmark_icon: Image,
    back_btn: Button,
    fwd_btn: Button,
    reload_btn: Button,
    shield_btn: Button,
    shield_badge: Label,
    downloads_btn: Button,
    downloads_badge: Label,
    menu_btn: Button,
    bookmarks_bar: GtkBox,
    suggest_box: GtkBox,
    find_bar: GtkBox,
    find_entry: Entry,
    find_count: Label,
    toast_label: Label,
    toast_revealer: Revealer,
    progress: ProgressBar,
    pub tabs: RefCell<Vec<Rc<Tab>>>,
    pub active: Cell<usize>,
    next_id: Cell<u64>,
    pub store: RefCell<Store>,
    store_path: PathBuf,
    session: RefCell<webkit6::NetworkSession>,
    rewards_session: RefCell<Option<webkit6::NetworkSession>>,
    pub shield: Arc<std::sync::Mutex<Shield>>,
    pub stats: RefCell<ShieldStats>,
    pub site_stats: RefCell<HashMap<String, ShieldStats>>,
    pub allowlist: RefCell<HashSet<String>>,
    filter: RefCell<Option<webkit6::UserContentFilter>>,
    filter_store: webkit6::UserContentFilterStore,
    filter_gen: Cell<u64>,
    pub downloads: RefCell<Vec<Rc<DownloadItem>>>,
    closed: RefCell<Vec<String>>,
    permissions: RefCell<HashMap<String, bool>>,
    pub search_engine: Arc<SearchEngine>,
    rewards_cookie: RefCell<Option<String>>,
    pub rewards_signed: Cell<bool>,
    pub rewards_points: RefCell<rewards::RewardsPoints>,
    suggest_items: RefCell<Vec<String>>,
    suggest_sel: Cell<i32>,
    suggest_gen: Cell<u64>,
    toast_gen: Cell<u64>,
    find_wired: RefCell<HashSet<u64>>,
}

impl App {
    pub fn settings(&self) -> Settings { self.store.borrow().settings.clone() }
    pub fn bookmarks(&self) -> Vec<Bookmark> { self.store.borrow().bookmarks.clone() }
    pub fn save_store(&self) {
        if let Err(e) = self.store.borrow().save(&self.store_path) {
            eprintln!("[Starbish] guardar store: {e}");
        }
    }
    pub fn update_settings<F: FnOnce(&mut Settings)>(&self, f: F) {
        {
            let mut store = self.store.borrow_mut();
            f(&mut store.settings);
            store.settings = store.settings.clean();
        }
        self.save_store();
    }
    pub fn current_tab(&self) -> Option<Rc<Tab>> {
        self.tabs.borrow().get(self.active.get()).cloned()
    }
    pub fn toast(&self, msg: &str) {
        self.toast_label.set_text(msg);
        self.toast_revealer.set_reveal_child(true);
        let gen = self.toast_gen.get() + 1;
        self.toast_gen.set(gen);
        let revealer = self.toast_revealer.clone();
        let cell = self.toast_gen.clone();
        gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(3200), move || {
            if cell.get() == gen { revealer.set_reveal_child(false); }
        });
    }
}

// ------------------------------------------------------------ construcción

fn web_settings() -> webkit6::Settings {
    let s = webkit6::Settings::new();
    s.set_user_agent(Some(UA));
    s.set_enable_developer_extras(false);
    s.set_enable_javascript(true);
    s.set_enable_page_cache(false);
    s.set_enable_offline_web_application_cache(false);
    s.set_enable_html5_local_storage(true);
    s.set_enable_dns_prefetching(false);
    s.set_javascript_can_open_windows_automatically(false);
    s.set_enable_fullscreen(true);
    s.set_enable_media_stream(true);
    s.set_enable_webrtc(true);
    s.set_media_playback_requires_user_gesture(false);
    s
}

fn make_session() -> webkit6::NetworkSession {
    let session = webkit6::NetworkSession::new_ephemeral();
    session.set_itp_enabled(true);
    session.set_persistent_credential_storage_enabled(false);
    if let Some(cm) = session.cookie_manager() {
        cm.set_accept_policy(webkit6::CookieAcceptPolicy::NoThirdParty);
    }
    session
}

impl App {
    fn build(gtk_app: &Application) -> Rc<App> {
        let store_path = config_dir().join("store.json");
        let _ = std::fs::create_dir_all(config_dir());
        let _ = std::fs::create_dir_all(cache_dir());
        let store = Store::load(&store_path);

        let window = ApplicationWindow::builder()
            .application(gtk_app)
            .title("Starbish Browser")
            .default_width(1280)
            .default_height(840)
            .build();
        if let Some(tex) = icons::texture("brand", 128) {
            window.set_icon_name(Some("starbish-browser"));
            let _ = tex;
        }

        let root = GtkBox::new(Orientation::Vertical, 0);

        // Pestañas
        let tabsbar = GtkBox::new(Orientation::Horizontal, 8);
        tabsbar.add_css_class("tabsbar");
        let brand = icons::brand_image(24);
        brand.set_valign(gtk4::Align::Center);
        tabsbar.append(&brand);
        let tabs_box = GtkBox::new(Orientation::Horizontal, 5);
        tabs_box.set_hexpand(false);
        tabs_box.set_valign(gtk4::Align::End);
        let tabs_scroll = ScrolledWindow::new();
        tabs_scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Never);
        tabs_scroll.set_child(Some(&tabs_box));
        tabs_scroll.set_hexpand(true);
        tabsbar.append(&tabs_scroll);
        let new_tab_btn = icon_button("plus", "Nueva pestaña (Ctrl+T)", "");
        tabsbar.append(&new_tab_btn);
        root.append(&tabsbar);

        // Toolbar
        let toolbar = GtkBox::new(Orientation::Horizontal, 8);
        toolbar.add_css_class("toolbar");
        let back_btn = icon_button("back", "Atrás (Alt+←)", "");
        let fwd_btn = icon_button("forward", "Adelante (Alt+→)", "");
        let reload_btn = icon_button("reload", "Recargar (Ctrl+R)", "");
        let home_btn = icon_button("home", "Inicio (Alt+Home)", "");
        for b in [&back_btn, &fwd_btn, &reload_btn, &home_btn] { toolbar.append(b); }

        let omni_wrap = GtkBox::new(Orientation::Horizontal, 6);
        omni_wrap.add_css_class("omnibox");
        omni_wrap.set_hexpand(true);
        let security_icon = icons::image("shield", 16);
        security_icon.set_valign(gtk4::Align::Center);
        omni_wrap.append(&security_icon);
        let omnibox = Entry::new();
        omnibox.set_placeholder_text(Some("Busca en Starbish o escribe una URL…"));
        omnibox.set_hexpand(true);
        omni_wrap.append(&omnibox);
        let bookmark_btn = icon_button("star", "Guardar marcador (Ctrl+D)", "icon-btn-sm");
        let bookmark_icon = icons::image("star", 17);
        bookmark_btn.set_child(Some(&bookmark_icon));
        omni_wrap.append(&bookmark_btn);
        let chip = label("Starbish", "search-chip");
        chip.set_valign(gtk4::Align::Center);
        omni_wrap.append(&chip);
        toolbar.append(&omni_wrap);

        let shield_btn = icon_button("shield", "Escudo Starbish", "");
        let shield_badge = label("0", "badge");
        shield_badge.set_valign(gtk4::Align::Start);
        let shield_wrap = GtkBox::new(Orientation::Horizontal, 0);
        shield_wrap.append(&shield_btn);
        shield_wrap.append(&shield_badge);
        toolbar.append(&shield_wrap);

        let downloads_btn = icon_button("download", "Descargas (Ctrl+J)", "");
        let downloads_badge = label("", "badge");
        downloads_badge.set_visible(false);
        downloads_badge.set_valign(gtk4::Align::Start);
        let dl_wrap = GtkBox::new(Orientation::Horizontal, 0);
        dl_wrap.append(&downloads_btn);
        dl_wrap.append(&downloads_badge);
        toolbar.append(&dl_wrap);

        let identity_btn = icon_button("identity", "Nueva Identidad (Ctrl+Shift+N)", "danger");
        toolbar.append(&identity_btn);
        let menu_btn = icon_button("sliders", "Menú y ajustes", "");
        toolbar.append(&menu_btn);
        root.append(&toolbar);

        let progress = ProgressBar::new();
        progress.set_visible(false);
        root.append(&progress);

        let suggest_box = GtkBox::new(Orientation::Vertical, 2);
        suggest_box.add_css_class("suggest");
        suggest_box.set_visible(false);
        root.append(&suggest_box);

        let bookmarks_bar = GtkBox::new(Orientation::Horizontal, 4);
        bookmarks_bar.add_css_class("bookmarksbar");
        root.append(&bookmarks_bar);

        // Find bar
        let find_bar = GtkBox::new(Orientation::Horizontal, 6);
        find_bar.add_css_class("findbar");
        find_bar.append(&icons::image("search", 16));
        let find_entry = Entry::new();
        find_entry.set_placeholder_text(Some("Buscar en esta página…"));
        find_entry.set_hexpand(true);
        find_bar.append(&find_entry);
        let find_count = label("", "dim small");
        find_bar.append(&find_count);
        let find_prev = icon_button("chevron-up", "Anterior (Shift+Enter)", "icon-btn-sm");
        let find_next = icon_button("chevron-down", "Siguiente (Enter)", "icon-btn-sm");
        let find_close = icon_button("x", "Cerrar (Esc)", "icon-btn-sm");
        find_bar.append(&find_prev);
        find_bar.append(&find_next);
        find_bar.append(&find_close);
        find_bar.set_visible(false);
        root.append(&find_bar);

        let stack = Stack::new();
        stack.set_vexpand(true);
        stack.set_hexpand(true);

        let toast_label = label("", "");
        let toast_box = GtkBox::new(Orientation::Horizontal, 0);
        toast_box.add_css_class("toast");
        toast_box.append(&toast_label);
        toast_box.set_halign(gtk4::Align::Center);
        toast_box.set_valign(gtk4::Align::End);
        toast_box.set_margin_bottom(22);
        let toast_revealer = Revealer::new();
        toast_revealer.set_transition_type(gtk4::RevealerTransitionType::SlideUp);
        toast_revealer.set_child(Some(&toast_box));
        toast_revealer.set_halign(gtk4::Align::Center);
        toast_revealer.set_valign(gtk4::Align::End);

        let overlay = Overlay::new();
        overlay.set_child(Some(&stack));
        overlay.add_overlay(&toast_revealer);
        overlay.set_vexpand(true);
        root.append(&overlay);
        window.set_child(Some(&root));

        let filter_store = webkit6::UserContentFilterStore::new(
            cache_dir().join("content-filters").to_string_lossy().as_ref(),
        );

        let app = Rc::new(App {
            window,
            gtk_app: gtk_app.clone(),
            tabs_box,
            stack,
            omnibox,
            security_icon,
            bookmark_icon,
            back_btn,
            fwd_btn,
            reload_btn,
            shield_btn,
            shield_badge,
            downloads_btn,
            downloads_badge,
            menu_btn,
            bookmarks_bar,
            suggest_box,
            find_bar,
            find_entry,
            find_count,
            toast_label,
            toast_revealer,
            progress,
            tabs: RefCell::new(Vec::new()),
            active: Cell::new(0),
            next_id: Cell::new(1),
            store: RefCell::new(store),
            store_path,
            session: RefCell::new(make_session()),
            rewards_session: RefCell::new(None),
            shield: Arc::new(std::sync::Mutex::new(Shield::new())),
            stats: RefCell::new(ShieldStats::default()),
            site_stats: RefCell::new(HashMap::new()),
            allowlist: RefCell::new(HashSet::new()),
            filter: RefCell::new(None),
            filter_store,
            filter_gen: Cell::new(0),
            downloads: RefCell::new(Vec::new()),
            closed: RefCell::new(Vec::new()),
            permissions: RefCell::new(HashMap::new()),
            search_engine: Arc::new(SearchEngine::new()),
            rewards_cookie: RefCell::new(None),
            rewards_signed: Cell::new(false),
            rewards_points: RefCell::new(rewards::RewardsPoints::default()),
            suggest_items: RefCell::new(Vec::new()),
            suggest_sel: Cell::new(-1),
            suggest_gen: Cell::new(0),
            toast_gen: Cell::new(0),
            find_wired: RefCell::new(HashSet::new()),
        });

        // Conexiones de la toolbar
        {
            let a = app.clone();
            new_tab_btn.connect_clicked(move |_| { a.open_tab(&a.settings().home_page.clone(), true); });
            let a = app.clone();
            app.back_btn.connect_clicked(move |_| a.go_back());
            let a = app.clone();
            app.fwd_btn.connect_clicked(move |_| a.go_forward());
            let a = app.clone();
            app.reload_btn.connect_clicked(move |_| a.reload_or_stop());
            let a = app.clone();
            home_btn.connect_clicked(move |_| {
                if let Some(t) = a.current_tab() { a.navigate(&t, &a.settings().home_page.clone()); }
            });
            let a = app.clone();
            bookmark_btn.connect_clicked(move |_| a.toggle_bookmark_current());
            let a = app.clone();
            app.shield_btn.connect_clicked(move |_| a.show_shield_panel());
            let a = app.clone();
            app.downloads_btn.connect_clicked(move |_| a.show_downloads_panel());
            let a = app.clone();
            identity_btn.connect_clicked(move |_| a.confirm_new_identity());
            let a = app.clone();
            app.menu_btn.connect_clicked(move |_| a.show_menu_panel());
            let a = app.clone();
            find_prev.connect_clicked(move |_| a.find_step(false));
            let a = app.clone();
            find_next.connect_clicked(move |_| a.find_step(true));
            let a = app.clone();
            find_close.connect_clicked(move |_| a.close_find());
        }
        app.wire_omnibox();
        app.wire_find();
        app.wire_keyboard();
        app.refresh_bookmarks_bar();
        app.hook_downloads(&app.session.borrow().clone());
        app.compile_shield_filter();
        app.fetch_shield_lists_async();
        if app.settings().rewards_enabled {
            app.ensure_rewards_session();
            app.refresh_rewards_state();
        }
        app
    }
}

// ---------------------------------------------------------------- pestañas

impl App {
    pub fn open_tab(self: &Rc<Self>, url: &str, activate: bool) -> Rc<Tab> {
        self.open_tab_session(url, activate, false)
    }

    pub fn open_tab_session(self: &Rc<Self>, url: &str, activate: bool, rewards: bool) -> Rc<Tab> {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        let manager = webkit6::UserContentManager::new();
        if self.settings().shield_enabled {
            if let Some(f) = self.filter.borrow().as_ref() {
                manager.add_filter(f);
            }
        }
        let session = if rewards {
            self.ensure_rewards_session();
            self.rewards_session.borrow().clone().unwrap_or_else(make_session)
        } else {
            self.session.borrow().clone()
        };
        let web = webkit6::WebView::builder()
            .network_session(&session)
            .user_content_manager(&manager)
            .settings(&web_settings())
            .build();
        web.set_zoom_level(self.settings().default_zoom);
        web.set_vexpand(true);
        web.set_hexpand(true);

        let internal = ScrolledWindow::new();
        internal.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        internal.add_css_class("page-scroll");
        internal.set_vexpand(true);
        internal.set_hexpand(true);

        let content = Stack::new();
        content.add_named(&internal, Some("internal"));
        content.add_named(&web, Some("web"));
        content.set_vexpand(true);
        content.set_hexpand(true);

        let page = GtkBox::new(Orientation::Vertical, 0);
        page.append(&content);
        self.stack.add_named(&page, Some(&format!("tab-{id}")));

        // Botón de pestaña
        let tab_btn = Button::new();
        tab_btn.add_css_class("tab");
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let spinner = Spinner::new();
        spinner.set_visible(false);
        row.append(&spinner);
        let favicon = icons::image("brand", 16);
        row.append(&favicon);
        let title_label = label("Nueva pestaña", "");
        title_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title_label.set_max_width_chars(24);
        title_label.set_hexpand(true);
        row.append(&title_label);
        let close_btn = icon_button("x", "Cerrar pestaña (Ctrl+W)", "tab-close");
        close_btn.set_child(Some(&icons::image("x", 13)));
        row.append(&close_btn);
        tab_btn.set_child(Some(&row));
        tab_btn.set_size_request(150, 38);
        tab_btn.set_hexpand(false);
        tab_btn.set_hexpand(false);
        self.tabs_box.append(&tab_btn);

        let tab = Rc::new(Tab {
            id,
            page,
            content,
            web,
            internal,
            tab_btn: tab_btn.clone(),
            title_label,
            favicon,
            spinner,
            url: RefCell::new(String::new()),
            title: RefCell::new("Nueva pestaña".to_string()),
            pinned: Cell::new(false),
            rewards,
            zoom: Cell::new(self.settings().default_zoom),
            loading: Cell::new(false),
            history: RefCell::new(Vec::new()),
            hist_idx: RefCell::new(0),
            counted: RefCell::new(HashSet::new()),
            manager,
        });
        self.tabs.borrow_mut().push(tab.clone());

        {
            let a = self.clone();
            let tid = id;
            tab_btn.connect_clicked(move |_| a.activate_tab_by_id(tid));
            let a = self.clone();
            close_btn.connect_clicked(move |_| a.close_tab_by_id(tid));
            // Clic medio cierra; clic derecho menú de pestaña
            let gesture = gtk4::GestureClick::new();
            gesture.set_button(0);
            let a = self.clone();
            gesture.connect_pressed(move |g, _, x, y| {
                let btn = g.current_button();
                if btn == 2 {
                    a.close_tab_by_id(tid);
                } else if btn == 3 {
                    a.show_tab_menu(tid, x, y);
                }
            });
            tab_btn.add_controller(gesture);
            // Arrastrar pa' reordenar
            let drag = gtk4::DragSource::new();
            drag.set_actions(gtk4::gdk::DragAction::MOVE);
            drag.connect_prepare(move |_, _, _| {
                Some(gtk4::gdk::ContentProvider::for_value(&tid.to_value()))
            });
            tab_btn.add_controller(drag);
            let drop = gtk4::DropTarget::new(u64::static_type(), gtk4::gdk::DragAction::MOVE);
            let a = self.clone();
            drop.connect_drop(move |_, value, _, _| {
                if let Ok(src) = value.get::<u64>() {
                    a.move_tab(src, tid);
                    return true;
                }
                false
            });
            tab_btn.add_controller(drop);
        }

        self.wire_web_signals(&tab);
        let target = url::normalize_input(url);
        self.navigate(&tab, &target);
        if activate {
            self.activate_tab_by_id(id);
        }
        self.refresh_tabs_ui();
        tab
    }

    pub fn activate_tab_by_id(self: &Rc<Self>, id: u64) {
        let idx = self.tabs.borrow().iter().position(|t| t.id == id);
        if let Some(i) = idx {
            self.active.set(i);
            let tab = self.tabs.borrow()[i].clone();
            self.stack.set_visible_child_name(&format!("tab-{}", tab.id));
            self.refresh_tabs_ui();
            self.refresh_chrome();

        }
    }

    pub fn close_tab_by_id(self: &Rc<Self>, id: u64) {
        let mut tabs = self.tabs.borrow_mut();
        let Some(idx) = tabs.iter().position(|t| t.id == id) else { return };
        if tabs.len() == 1 {
            drop(tabs);
            self.navigate(&self.current_tab().unwrap(), url::NEWTAB_URL);
            return;
        }
        let tab = tabs.remove(idx);
        drop(tabs);
        if !tab.is_internal() {
            self.closed.borrow_mut().push(tab.url());
        }
        self.stack.remove(&tab.page);
        self.tabs_box.remove(&tab.tab_btn);
        tab.web.stop_loading();
        let active = self.active.get().min(self.tabs.borrow().len() - 1);
        self.active.set(active);
        if let Some(t) = self.current_tab() {
            self.stack.set_visible_child_name(&format!("tab-{}", t.id));
        }
        self.refresh_tabs_ui();
        self.refresh_chrome();
    }

    fn move_tab(self: &Rc<Self>, src_id: u64, dst_id: u64) {
        if src_id == dst_id { return; }
        let mut tabs = self.tabs.borrow_mut();
        let Some(src) = tabs.iter().position(|t| t.id == src_id) else { return };
        let Some(dst) = tabs.iter().position(|t| t.id == dst_id) else { return };
        let tab = tabs.remove(src);
        tabs.insert(dst, tab);
        drop(tabs);
        // Reordenar botones en la barra
        let order: Vec<Button> = self.tabs.borrow().iter().map(|t| t.tab_btn.clone()).collect();
        for b in &order { self.tabs_box.remove(b); }
        for b in &order { self.tabs_box.append(b); }
        if let Some(cur) = self.current_tab() {
            let _ = cur;
        }
        // Mantener activa la misma pestaña visible
        let visible = self.stack.visible_child_name().map(|s| s.to_string());
        if let Some(name) = visible {
            if let Some(id) = name.strip_prefix("tab-").and_then(|s| s.parse::<u64>().ok()) {
                if let Some(i) = self.tabs.borrow().iter().position(|t| t.id == id) {
                    self.active.set(i);
                }
            }
        }
        self.refresh_tabs_ui();
    }

    pub fn refresh_tabs_ui(&self) {
        let active = self.active.get();
        for (i, tab) in self.tabs.borrow().iter().enumerate() {
            if i == active {
                tab.tab_btn.add_css_class("active");
            } else {
                tab.tab_btn.remove_css_class("active");
            }
            if tab.pinned.get() {
                tab.tab_btn.add_css_class("pinned");
                tab.title_label.set_visible(false);
                tab.tab_btn.set_size_request(52, 38);
            } else {
                tab.tab_btn.remove_css_class("pinned");
                tab.title_label.set_visible(true);
                tab.tab_btn.set_size_request(150, 38);
            }
            tab.title_label.set_text(&tab.title());
            tab.tab_btn.set_tooltip_text(Some(&format!("{}\n{}", tab.title(), tab.url())));
        }
    }

    pub fn navigate(self: &Rc<Self>, tab: &Rc<Tab>, raw_url: &str) {
        let target = url::normalize_input(raw_url);
        // Historial propio (solo sesión, nunca se guarda)
        {
            let mut hist = tab.history.borrow_mut();
            let mut idx = tab.hist_idx.borrow_mut();
            if hist.get(*idx).map(|s| s.as_str()) != Some(target.as_str()) {
                hist.truncate(*idx + 1);
                hist.push(target.clone());
                *idx = hist.len() - 1;
            }
        }
        self.load_in_tab(tab, &target);
    }

    fn load_in_tab(self: &Rc<Self>, tab: &Rc<Tab>, target: &str) {
        *tab.url.borrow_mut() = target.to_string();
        tab.counted.borrow_mut().clear();
        if url::is_internal_url(target) {
            tab.web.stop_loading();
            tab.loading.set(false);
            tab.spinner.set_visible(false);
            tab.spinner.stop();
            let widget = pages::build_internal(self, tab, target);
            tab.internal.set_child(Some(&widget));
            tab.content.set_visible_child_name("internal");
            let title = pages::internal_title(target);
            *tab.title.borrow_mut() = title.to_string();
            tab.favicon.set_paintable(icons::texture("brand", 32).as_ref());
        } else {
            tab.content.set_visible_child_name("web");
            tab.loading.set(true);
            tab.spinner.set_visible(true);
            tab.spinner.start();
            tab.web.load_uri(target);
        }
        if self.current_tab().map(|t| t.id) == Some(tab.id) {
            self.refresh_chrome();
        }
        self.refresh_tabs_ui();
    }

    pub fn refresh_current_internal(self: &Rc<Self>) {
        if let Some(tab) = self.current_tab() {
            if tab.is_internal() {
                let u = tab.url();
                let widget = pages::build_internal(self, &tab, &u);
                tab.internal.set_child(Some(&widget));
            }
        }
    }

    pub fn go_back(self: &Rc<Self>) {
        let Some(tab) = self.current_tab() else { return };
        let idx = *tab.hist_idx.borrow();
        if idx == 0 { return; }
        let prev = tab.history.borrow()[idx - 1].clone();
        *tab.hist_idx.borrow_mut() = idx - 1;
        if !url::is_internal_url(&prev) && !tab.is_internal() && tab.web.can_go_back() {
            tab.web.go_back();
        } else {
            self.load_in_tab(&tab, &prev);
        }
    }
    pub fn go_forward(self: &Rc<Self>) {
        let Some(tab) = self.current_tab() else { return };
        let idx = *tab.hist_idx.borrow();
        let next = tab.history.borrow().get(idx + 1).cloned();
        let Some(next) = next else { return };
        *tab.hist_idx.borrow_mut() = idx + 1;
        if !url::is_internal_url(&next) && !tab.is_internal() && tab.web.can_go_forward() {
            tab.web.go_forward();
        } else {
            self.load_in_tab(&tab, &next);
        }
    }
    pub fn reload_or_stop(self: &Rc<Self>) {
        let Some(tab) = self.current_tab() else { return };
        if tab.loading.get() {
            tab.web.stop_loading();
            tab.loading.set(false);
            tab.spinner.stop();
            tab.spinner.set_visible(false);
        } else if tab.is_internal() {
            self.refresh_current_internal();
        } else {
            tab.web.reload();
        }
        self.refresh_chrome();
    }

    pub fn refresh_chrome(&self) {
        let Some(tab) = self.current_tab() else { return };
        let u = tab.url();
        if self.omnibox.text().as_str() != u && !self.omnibox.has_focus() {
            self.omnibox.set_text(&u);
        }
        let (icon, tip) = match url::security_state(&u) {
            url::SecurityState::Secure => ("lock", "Conexión segura (HTTPS)"),
            url::SecurityState::Local => ("home", "Sitio local"),
            url::SecurityState::Insecure => ("alert", "No seguro (HTTP)"),
            url::SecurityState::Internal => ("shield", "Página interna de Starbish"),
        };
        if let Some(tex) = icons::texture(icon, 32) {
            self.security_icon.set_paintable(Some(&tex));
        }
        self.security_icon.set_tooltip_text(Some(tip));
        let idx = *tab.hist_idx.borrow();
        self.back_btn.set_sensitive(idx > 0 || tab.web.can_go_back());
        self.fwd_btn.set_sensitive(
            idx + 1 < tab.history.borrow().len() || tab.web.can_go_forward(),
        );
        let reload_icon = if tab.loading.get() { "stop" } else { "reload" };
        self.reload_btn.set_child(Some(&icons::image(reload_icon, 20)));
        self.reload_btn.set_tooltip_text(Some(if tab.loading.get() { "Detener (Esc)" } else { "Recargar (Ctrl+R)" }));
        let bookmarked = store::is_bookmarked(&self.bookmarks(), &u);
        if let Some(tex) = icons::texture(if bookmarked { "star-filled" } else { "star" }, 34) {
            self.bookmark_icon.set_paintable(Some(&tex));
        }
        let total = self.stats.borrow().total;
        self.shield_badge.set_text(&total.to_string());
        self.window.set_title(Some(&format!("{} — Starbish", tab.title())));
    }

    pub fn toggle_bookmark_current(self: &Rc<Self>) {
        let Some(tab) = self.current_tab() else { return };
        let u = tab.url();
        if url::is_internal_url(&u) {
            self.toast("Las páginas internas no se guardan como marcadores");
            return;
        }
        let mut store = self.store.borrow_mut();
        if store::is_bookmarked(&store.bookmarks, &u) {
            store::remove_bookmark(&mut store.bookmarks, &u);
            drop(store);
            self.toast("Marcador eliminado");
        } else if let Some(bm) = store::clean_bookmark(&tab.title(), &u, now_ms()) {
            store::add_bookmark(&mut store.bookmarks, bm);
            drop(store);
            self.toast("Guardado en marcadores");
        }
        self.save_store();
        self.refresh_bookmarks_bar();
        self.refresh_chrome();
    }

    pub fn refresh_bookmarks_bar(self: &Rc<Self>) {
        while let Some(child) = self.bookmarks_bar.first_child() {
            self.bookmarks_bar.remove(&child);
        }
        let show = self.settings().bookmarks_bar && !self.bookmarks().is_empty();
        self.bookmarks_bar.set_visible(show);
        if !show { return; }
        for bm in self.bookmarks() {
            let b = Button::with_label(&bm.title);
            b.add_css_class("chip");
            b.set_tooltip_text(Some(&bm.url));
            let a = self.clone();
            let url = bm.url.clone();
            b.connect_clicked(move |_| {
                if let Some(t) = a.current_tab() { a.navigate(&t, &url); }
            });
            let gesture = gtk4::GestureClick::new();
            gesture.set_button(2);
            let a = self.clone();
            let url = bm.url.clone();
            gesture.connect_pressed(move |_, _, _, _| { a.open_tab(&url, false); });
            b.add_controller(gesture);
            self.bookmarks_bar.append(&b);
        }
    }
}

// ------------------------------------------------------- señales WebKit

impl App {
    fn wire_web_signals(self: &Rc<Self>, tab: &Rc<Tab>) {
        let weak_app = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);

        // Título / URI / progreso / favicon
        {
            let (wa, wt) = (weak_app.clone(), weak_tab.clone());
            tab.web.connect_title_notify(move |web| {
                if let (Some(app), Some(tab)) = (wa.upgrade(), wt.upgrade()) {
                    if let Some(t) = web.title() {
                        if !t.is_empty() {
                            *tab.title.borrow_mut() = t.to_string();
                        }
                    }
                    app.refresh_tabs_ui();
                    if app.current_tab().map(|x| x.id) == Some(tab.id) { app.refresh_chrome(); }
                }
            });
            let (wa, wt) = (weak_app.clone(), weak_tab.clone());
            tab.web.connect_uri_notify(move |web| {
                if let (Some(app), Some(tab)) = (wa.upgrade(), wt.upgrade()) {
                    if let Some(uri) = web.uri() {
                        let uri = uri.to_string();
                        if !url::is_internal_url(&tab.url()) && tab.url() != uri {
                            *tab.url.borrow_mut() = uri.clone();
                            // Navegación dentro de la página: al historial de sesión
                            let mut hist = tab.history.borrow_mut();
                            let mut idx = tab.hist_idx.borrow_mut();
                            if hist.get(*idx).map(|s| s.as_str()) != Some(uri.as_str()) {
                                hist.truncate(*idx + 1);
                                hist.push(uri);
                                *idx = hist.len() - 1;
                            }
                        }
                    }
                    if app.current_tab().map(|x| x.id) == Some(tab.id) { app.refresh_chrome(); }
                    app.refresh_tabs_ui();
                }
            });
            let (wa, wt) = (weak_app.clone(), weak_tab.clone());
            tab.web.connect_favicon_notify(move |web| {
                if let (Some(_app), Some(tab)) = (wa.upgrade(), wt.upgrade()) {
                    if let Some(fav) = web.favicon() {
                        tab.favicon.set_paintable(Some(&fav));
                    }
                }
            });
            let (wa, wt) = (weak_app.clone(), weak_tab.clone());
            tab.web.connect_estimated_load_progress_notify(move |web| {
                if let (Some(app), Some(tab)) = (wa.upgrade(), wt.upgrade()) {
                    if app.current_tab().map(|x| x.id) == Some(tab.id) {
                        let p = web.estimated_load_progress();
                        app.progress.set_fraction(p);
                        app.progress.set_visible(tab.loading.get() && p < 1.0);
                    }
                }
            });
        }

        // Carga
        {
            let (wa, wt) = (weak_app.clone(), weak_tab.clone());
            tab.web.connect_load_changed(move |web, event| {
                if let (Some(app), Some(tab)) = (wa.upgrade(), wt.upgrade()) {
                    match event {
                        webkit6::LoadEvent::Started => {
                            tab.loading.set(true);
                            tab.spinner.set_visible(true);
                            tab.spinner.start();
                        }
                        webkit6::LoadEvent::Finished => {
                            tab.loading.set(false);
                            tab.spinner.stop();
                            tab.spinner.set_visible(false);
                            if tab.rewards {
                                app.refresh_rewards_state();
                            }
                        }
                        _ => {}
                    }
                    let _ = web;
                    if app.current_tab().map(|x| x.id) == Some(tab.id) { app.refresh_chrome(); }
                }
            });
            let (wa, wt) = (weak_app.clone(), weak_tab.clone());
            tab.web.connect_load_failed(move |_web, _event, failing_uri, error| {
                if let (Some(app), Some(tab)) = (wa.upgrade(), wt.upgrade()) {
                    if error.code() == 302 {
                        return true; // carga interrumpida por política/descarga
                    }
                    tab.loading.set(false);
                    tab.spinner.stop();
                    tab.spinner.set_visible(false);
                    let widget = pages::build_error(&app, &tab, failing_uri, &error.message());
                    tab.internal.set_child(Some(&widget));
                    tab.content.set_visible_child_name("internal");
                    *tab.title.borrow_mut() = "No se pudo cargar".to_string();
                    app.refresh_tabs_ui();
                    app.refresh_chrome();
                    return true;
                }
                false
            });
        }

        // Política de navegación: esquemas peligrosos fuera, _blank a pestaña
        {
            let (wa, wt) = (weak_app.clone(), weak_tab.clone());
            tab.web.connect_decide_policy(move |_web, decision, dtype| {
                let (Some(app), Some(tab)) = (wa.upgrade(), wt.upgrade()) else { return false };
                if dtype == webkit6::PolicyDecisionType::NavigationAction
                    || dtype == webkit6::PolicyDecisionType::NewWindowAction
                {
                    if let Some(nav) = decision.downcast_ref::<webkit6::NavigationPolicyDecision>() {
                        if let Some(action) = nav.navigation_action() {
                            if let Some(req) = action.request() {
                                if let Some(uri) = req.uri() {
                                    let uri = uri.to_string();
                                    if uri.starts_with("starbish://") {
                                        decision.ignore();
                                        app.navigate(&tab, &uri);
                                        return true;
                                    }
                                    if !url::is_safe_url(&uri) {
                                        decision.ignore();
                                        app.toast("Enlace bloqueado: esquema no permitido");
                                        return true;
                                    }
                                    if dtype == webkit6::PolicyDecisionType::NewWindowAction {
                                        decision.ignore();
                                        app.open_tab(&uri, true);
                                        return true;
                                    }
                                }
                            }
                        }
                    }
                }
                if dtype == webkit6::PolicyDecisionType::Response {
                    if let Some(resp) = decision.downcast_ref::<webkit6::ResponsePolicyDecision>() {
                        if !resp.is_mime_type_supported() {
                            decision.download();
                            return true;
                        }
                    }
                }
                false
            });
            // window.open
            let wa = weak_app.clone();
            tab.web.connect_create(move |_web, action| {
                if let Some(app) = wa.upgrade() {
                    if let Some(req) = action.request() {
                        if let Some(uri) = req.uri() {
                            let uri = uri.to_string();
                            if url::is_safe_url(&uri) {
                                app.open_tab(&uri, true);
                            }
                        }
                    }
                }
                None
            });
        }

        // Escudo: contar recursos clasificados (el bloqueo real lo hace
        // el content filter compilado; WebKit no reporta qué bloqueó).
        {
            let (wa, wt) = (weak_app.clone(), weak_tab.clone());
            tab.web.connect_resource_load_started(move |_web, _resource, request| {
                if let (Some(app), Some(tab)) = (wa.upgrade(), wt.upgrade()) {
                    if !app.settings().shield_enabled { return; }
                    let Some(uri) = request.uri() else { return };
                    let uri = uri.to_string();
                    let domain = url::domain_of(&tab.url());
                    if app.allowlist.borrow().contains(&domain) { return; }
                    let kind = app.shield.lock().ok().and_then(|s| s.classify(&uri));
                    if let Some(kind) = kind {
                        if tab.counted.borrow_mut().insert(uri) {
                            app.stats.borrow_mut().record(kind);
                            app.site_stats.borrow_mut().entry(domain).or_default().record(kind);
                            app.refresh_chrome();
                        }
                    }
                }
            });
        }

        // Permisos: nunca en silencio
        {
            let (wa, wt) = (weak_app.clone(), weak_tab.clone());
            tab.web.connect_permission_request(move |_web, request| {
                if let (Some(app), Some(tab)) = (wa.upgrade(), wt.upgrade()) {
                    app.handle_permission(&tab, request);
                    return true;
                }
                false
            });
        }

        // Menú contextual propio
        {
            let (wa, wt) = (weak_app.clone(), weak_tab.clone());
            tab.web.connect_context_menu(move |_web, menu, hit| {
                if let (Some(app), Some(tab)) = (wa.upgrade(), wt.upgrade()) {
                    app.build_context_menu(menu, hit, &tab);
                    return false;
                }
                false
            });
        }

        // Diálogos JS y autenticación
        {
            let wa = weak_app.clone();
            tab.web.connect_script_dialog(move |_web, dialog| {
                if let Some(app) = wa.upgrade() {
                    app.handle_script_dialog(dialog);
                    return true;
                }
                false
            });
            let wa = weak_app.clone();
            tab.web.connect_authenticate(move |_web, request| {
                if let Some(app) = wa.upgrade() {
                    app.handle_auth(request);
                    return true;
                }
                false
            });
        }
    }

    fn handle_permission(self: &Rc<Self>, tab: &Rc<Tab>, request: &webkit6::PermissionRequest) {
        // Pointer lock / pantalla completa: se conceden como en la 1.8
        if request.downcast_ref::<webkit6::PointerLockPermissionRequest>().is_some() {
            request.allow();
            return;
        }
        let (kind, label_text) = if let Some(um) = request.downcast_ref::<webkit6::UserMediaPermissionRequest>() {
            let video = um.is_for_video_device();
            let audio = um.is_for_audio_device();
            match (video, audio) {
                (true, true) => ("camera-mic", "usar tu cámara y micrófono"),
                (true, false) => ("camera", "usar tu cámara"),
                _ => ("microphone", "usar tu micrófono"),
            }
        } else if request.downcast_ref::<webkit6::GeolocationPermissionRequest>().is_some() {
            ("geolocation", "saber tu ubicación")
        } else if request.downcast_ref::<webkit6::NotificationPermissionRequest>().is_some() {
            ("notifications", "enviarte notificaciones")
        } else if false {
            ("clipboard", "leer tu portapapeles")
        } else if request.downcast_ref::<webkit6::DeviceInfoPermissionRequest>().is_some() {
            ("device-info", "ver información de tus dispositivos")
        } else {
            request.deny();
            return;
        };
        let origin = {
            let u = tab.url();
            match url::domain_of(&u) {
                d if !d.is_empty() => d,
                _ => u.clone(),
            }
        };
        let key = format!("{origin}|{kind}");
        if let Some(granted) = self.permissions.borrow().get(&key).copied() {
            if granted { request.allow(); } else { request.deny(); }
            return;
        }
        let req = request.clone();
        let app = self.clone();
        self.confirm_dialog(
            "Permiso del sitio",
            &format!("{origin} quiere {label_text}. ¿Lo permites en esta sesión?"),
            "Permitir",
            "Bloquear",
            move |granted| {
                app.permissions.borrow_mut().insert(key, granted);
                if granted { req.allow(); } else { req.deny(); }
            },
        );
    }

    pub fn confirm_dialog<F: FnOnce(bool) + 'static>(
        self: &Rc<Self>,
        title: &str,
        body: &str,
        accept: &str,
        cancel: &str,
        on_done: F,
    ) {
        let dialog = gtk4::AlertDialog::builder()
            .modal(true)
            .message(title)
            .detail(body)
            .buttons([cancel, accept])
            .default_button(0)
            .cancel_button(0)
            .build();
        let window = self.window.clone();
        gtk4::glib::MainContext::default().spawn_local(async move {
            let result = dialog.choose_future(Some(&window)).await;
            on_done(matches!(result, Ok(1)));
        });
    }

    fn handle_script_dialog(self: &Rc<Self>, dialog: &webkit6::ScriptDialog) {
        let message = dialog.message().map(|s| s.to_string()).unwrap_or_default();
        match dialog.dialog_type() {
            webkit6::ScriptDialogType::Alert => {
                let d = dialog.clone();
                self.confirm_dialog("Starbish", &message, "Aceptar", "Cerrar", move |_| d.close());
            }
            webkit6::ScriptDialogType::Confirm => {
                let d = dialog.clone();
                self.confirm_dialog("Starbish", &message, "Aceptar", "Cancelar", move |ok| {
                    d.confirm_set_confirmed(ok);
                    d.close();
                });
            }
            webkit6::ScriptDialogType::Prompt => {
                let d = dialog.clone();
                let default = dialog.prompt_get_default_text().map(|s| s.to_string()).unwrap_or_default();
                self.prompt_dialog("Starbish", &message, &default, false, move |text| {
                    if let Some(t) = text {
                        d.prompt_set_text(&t);
                        d.confirm_set_confirmed(true);
                    }
                    d.close();
                });
            }
            _ => dialog.close(),
        }
    }

    pub fn prompt_dialog<F: Fn(Option<String>) + 'static>(
        self: &Rc<Self>,
        title: &str,
        body: &str,
        default: &str,
        password: bool,
        on_done: F,
    ) {
        let win = gtk4::Window::builder()
            .title(title)
            .modal(true)
            .transient_for(&self.window)
            .default_width(420)
            .resizable(false)
            .build();
        let root = GtkBox::new(Orientation::Vertical, 12);
        root.set_margin_top(18);
        root.set_margin_bottom(18);
        root.set_margin_start(18);
        root.set_margin_end(18);
        let l = label(body, "");
        l.set_wrap(true);
        root.append(&l);
        let entry = Entry::new();
        entry.set_text(default);
        entry.add_css_class("field");
        if password {
            entry.set_visibility(false);
            entry.set_input_purpose(gtk4::InputPurpose::Password);
        }
        root.append(&entry);
        let buttons = GtkBox::new(Orientation::Horizontal, 8);
        buttons.set_halign(gtk4::Align::End);
        let cancel = Button::with_label("Cancelar");
        cancel.add_css_class("ghost");
        let accept = Button::with_label("Aceptar");
        accept.add_css_class("primary");
        buttons.append(&cancel);
        buttons.append(&accept);
        root.append(&buttons);
        win.set_child(Some(&root));
        let done = Rc::new(RefCell::new(Some(on_done)));
        {
            let win2 = win.clone();
            let done_c = done.clone();
            cancel.connect_clicked(move |_| {
                if let Some(f) = done_c.borrow_mut().take() { f(None); }
                win2.close();
            });
            let win2 = win.clone();
            let done_a = done.clone();
            let entry2 = entry.clone();
            accept.connect_clicked(move |_| {
                if let Some(f) = done_a.borrow_mut().take() { f(Some(entry2.text().to_string())); }
                win2.close();
            });
            let win2 = win.clone();
            let done = done.clone();
            entry.connect_activate(move |e| {
                if let Some(f) = done.borrow_mut().take() { f(Some(e.text().to_string())); }
                win2.close();
            });
        }
        win.present();
        entry.grab_focus();
    }

    fn handle_auth(self: &Rc<Self>, request: &webkit6::AuthenticationRequest) {
        let host = request.host().map(|s| s.to_string()).unwrap_or_default();
        let req = request.clone();
        let app = self.clone();
        self.prompt_dialog(
            "Iniciar sesión",
            &format!("{host} pide usuario y contraseña. Usuario:"),
            "",
            false,
            move |user| {
                let Some(user) = user else { req.cancel(); return };
                let req2 = req.clone();
                app.prompt_dialog("Iniciar sesión", "Contraseña:", "", true, move |pass| {
                    match pass {
                        Some(pass) => {
                            let cred = webkit6::Credential::new(
                                &user,
                                &pass,
                                webkit6::CredentialPersistence::ForSession,
                            );
                            req2.authenticate(Some(&cred));
                        }
                        None => req2.cancel(),
                    }
                });
            },
        );
    }

    fn build_context_menu(
        self: &Rc<Self>,
        menu: &webkit6::ContextMenu,
        hit: &webkit6::HitTestResult,
        tab: &Rc<Tab>,
    ) {
        // Acciones propias al principio del menú de WebKit
        let mut prepend: Vec<webkit6::ContextMenuItem> = Vec::new();
        if hit.context_is_link() {
            if let Some(uri) = hit.link_uri() {
                let uri = uri.to_string();
                if url::is_safe_url(&uri) {
                    let action = gtk4::gio::SimpleAction::new("open-new-tab", None);
                    let a = self.clone();
                    let u = uri.clone();
                    action.connect_activate(move |_, _| { a.open_tab(&u, true); });
                    prepend.push(webkit6::ContextMenuItem::from_gaction(
                        &action, "Abrir enlace en pestaña nueva", None,
                    ));
                    let action = gtk4::gio::SimpleAction::new("copy-link", None);
                    let a = self.clone();
                    let u = uri.clone();
                    action.connect_activate(move |_, _| {
                        a.window.clipboard().set_text(&u);
                        a.toast("Enlace copiado");
                    });
                    prepend.push(webkit6::ContextMenuItem::from_gaction(
                        &action, "Copiar enlace", None,
                    ));
                }
            }
        }
        if hit.context_is_selection() {
            let action = gtk4::gio::SimpleAction::new("search-selection", None);
            let a = self.clone();
            let t = tab.clone();
            action.connect_activate(move |_, _| {
                let a = a.clone();
                let web = t.web.clone();
                gtk4::glib::MainContext::default().spawn_local(async move {
                    let result = web
                        .evaluate_javascript_future(
                            "window.getSelection ? window.getSelection().toString() : ''",
                            None,
                            None,
                        )
                        .await;
                    match result {
                        Ok(value) => {
                            let text = value.to_str().trim().to_string();
                            if text.is_empty() {
                                a.toast("No hay texto seleccionado");
                            } else {
                                let url = url::search_url(&text, 1, "", "");
                                a.open_tab(&url, true);
                            }
                        }
                        Err(_) => a.toast("No se pudo leer la selección"),
                    }
                });
            });
            prepend.push(webkit6::ContextMenuItem::from_gaction(
                &action, "Buscar en Starbish", None,
            ));
        }
        for (i, item) in prepend.into_iter().enumerate() {
            menu.insert(&item, i as i32);
        }
    }
}

// ------------------------------------------------- omnibox / find / teclas

impl App {
    fn wire_omnibox(self: &Rc<Self>) {
        let a = self.clone();
        self.omnibox.connect_activate(move |entry| {
            let text = entry.text().to_string();
            let sel = a.suggest_sel.get();
            let chosen = if sel >= 0 {
                a.suggest_items.borrow().get(sel as usize).cloned().unwrap_or(text)
            } else {
                text
            };
            a.hide_suggestions();
            if let Some(tab) = a.current_tab() {
                a.navigate(&tab, &chosen);
                if !tab.is_internal() {
                    tab.web.grab_focus();
                }
            }
        });
        let a = self.clone();
        self.omnibox.connect_changed(move |entry| {
            a.on_omnibox_changed(&entry.text());
        });
        let key = gtk4::EventControllerKey::new();
        let a = self.clone();
        key.connect_key_pressed(move |_, keyval, _, _| {
            use gtk4::gdk::Key;
            let n = a.suggest_items.borrow().len() as i32;
            match keyval {
                Key::Down if n > 0 => {
                    a.suggest_sel.set((a.suggest_sel.get() + 1).min(n - 1));
                    a.render_suggestions();
                    gtk4::glib::Propagation::Stop
                }
                Key::Up if n > 0 => {
                    a.suggest_sel.set((a.suggest_sel.get() - 1).max(-1));
                    a.render_suggestions();
                    gtk4::glib::Propagation::Stop
                }
                Key::Escape => {
                    a.hide_suggestions();
                    if let Some(tab) = a.current_tab() {
                        a.omnibox.set_text(&tab.url());
                    }
                    gtk4::glib::Propagation::Stop
                }
                _ => gtk4::glib::Propagation::Proceed,
            }
        });
        self.omnibox.add_controller(key);
    }

    fn on_omnibox_changed(self: &Rc<Self>, text: &str) {
        let q = text.trim().to_string();
        if q.chars().count() < 2 || url::looks_like_host(&q) || q.contains("://") {
            self.hide_suggestions();
            return;
        }
        let gen = self.suggest_gen.get() + 1;
        self.suggest_gen.set(gen);
        let engine = self.search_engine.clone();
        let cookie = self.rewards_cookie_header();
        let (tx, rx) = async_channel::bounded::<Vec<String>>(1);
        std::thread::spawn(move || {
            let items = engine.suggestions(&q, cookie.as_deref());
            let _ = tx.send_blocking(items);
        });
        let a = self.clone();
        gtk4::glib::MainContext::default().spawn_local(async move {
            if let Ok(items) = rx.recv().await {
                if a.suggest_gen.get() == gen && a.omnibox.has_focus() {
                    *a.suggest_items.borrow_mut() = items;
                    a.suggest_sel.set(-1);
                    a.render_suggestions();
                }
            }
        });
    }

    fn render_suggestions(self: &Rc<Self>) {
        while let Some(child) = self.suggest_box.first_child() {
            self.suggest_box.remove(&child);
        }
        let items = self.suggest_items.borrow().clone();
        if items.is_empty() {
            self.suggest_box.set_visible(false);
            return;
        }
        for (i, item) in items.iter().enumerate() {
            let row = GtkBox::new(Orientation::Horizontal, 10);
            row.append(&icons::image("search", 15));
            row.append(&label(item, ""));
            let b = Button::new();
            b.set_child(Some(&row));
            b.add_css_class("suggest-row");
            if i as i32 == self.suggest_sel.get() {
                b.add_css_class("selected");
            }
            let a = self.clone();
            let text = item.clone();
            b.connect_clicked(move |_| {
                a.hide_suggestions();
                a.omnibox.set_text(&text);
                if let Some(tab) = a.current_tab() {
                    a.navigate(&tab, &text);
                }
            });
            self.suggest_box.append(&b);
        }
        self.suggest_box.set_visible(true);
    }

    fn hide_suggestions(&self) {
        self.suggest_items.borrow_mut().clear();
        self.suggest_sel.set(-1);
        self.suggest_box.set_visible(false);
    }

    fn wire_find(self: &Rc<Self>) {
        let a = self.clone();
        self.find_entry.connect_changed(move |entry| {
            a.run_find(&entry.text(), true);
        });
        let a = self.clone();
        self.find_entry.connect_activate(move |_| a.find_step(true));
        let key = gtk4::EventControllerKey::new();
        let a = self.clone();
        key.connect_key_pressed(move |_, keyval, _, state| {
            use gtk4::gdk::{Key, ModifierType};
            if keyval == Key::Escape {
                a.close_find();
                return gtk4::glib::Propagation::Stop;
            }
            if (keyval == Key::Return || keyval == Key::KP_Enter)
                && state.contains(ModifierType::SHIFT_MASK)
            {
                a.find_step(false);
                return gtk4::glib::Propagation::Stop;
            }
            gtk4::glib::Propagation::Proceed
        });
        self.find_entry.add_controller(key);
    }

    pub fn open_find(self: &Rc<Self>) {
        self.find_bar.set_visible(true);
        self.find_entry.grab_focus();
        self.find_entry.select_region(0, -1);
        let text = self.find_entry.text().to_string();
        if !text.is_empty() {
            self.run_find(&text, true);
        }
    }
    pub fn close_find(self: &Rc<Self>) {
        self.find_bar.set_visible(false);
        if let Some(tab) = self.current_tab() {
            if !tab.is_internal() {
                if let Some(fc)=tab.web.find_controller(){fc.search_finish();};
                tab.web.grab_focus();
            }
        }
    }
    fn run_find(&self, text: &str, _forward: bool) {
        let Some(tab) = self.current_tab() else { return };
        if tab.is_internal() {
            self.find_count.set_text("Página interna");
            return;
        }
        let Some(fc) = tab.web.find_controller() else { return };
        if text.is_empty() {
            fc.search_finish();
            self.find_count.set_text("");
            return;
        }
        let options = webkit6::FindOptions::CASE_INSENSITIVE
            | webkit6::FindOptions::WRAP_AROUND
            | webkit6::FindOptions::BACKWARDS;
        // Sin BACKWARDS pa' buscar hacia adelante
        let options = options - webkit6::FindOptions::BACKWARDS;
        fc.search(text, options.bits(), u32::MAX);
        fc.count_matches(text, options.bits(), u32::MAX);
        if self.find_wired.borrow_mut().insert(tab.id) {
            let count_label = self.find_count.clone();
            fc.connect_counted_matches(move |_, count| {
                count_label.set_text(&format!("{count} coincidencias"));
            });
        }
    }
    fn find_step(&self, forward: bool) {
        let Some(tab) = self.current_tab() else { return };
        if tab.is_internal() { return; }
        let Some(fc) = tab.web.find_controller() else { return };
        if forward { fc.search_next(); } else { fc.search_previous(); }
    }

    pub fn set_zoom(self: &Rc<Self>, direction: i32) {
        let Some(tab) = self.current_tab() else { return };
        let z = if direction == 0 {
            1.0
        } else {
            url::next_zoom(tab.zoom.get(), direction)
        };
        tab.zoom.set(z);
        tab.web.set_zoom_level(z);
        self.toast(&format!("Zoom {}%", (z * 100.0).round() as i32));
    }

    fn wire_keyboard(self: &Rc<Self>) {
        let key = gtk4::EventControllerKey::new();
        key.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let a = self.clone();
        key.connect_key_pressed(move |_, keyval, _, state| {
            a.handle_key(keyval, state)
        });
        self.window.add_controller(key);
    }

    fn handle_key(self: &Rc<Self>, keyval: gtk4::gdk::Key, state: gtk4::gdk::ModifierType) -> gtk4::glib::Propagation {
        use gtk4::gdk::{Key, ModifierType};
        let ctrl = state.contains(ModifierType::CONTROL_MASK);
        let shift = state.contains(ModifierType::SHIFT_MASK);
        let alt = state.contains(ModifierType::ALT_MASK);
        let stop = gtk4::glib::Propagation::Stop;
        let go = gtk4::glib::Propagation::Proceed;
        let typing = self.omnibox.has_focus() || self.find_entry.has_focus()
            || gtk4::prelude::GtkWindowExt::focus(&self.window).map(|w| w.is::<Entry>()).unwrap_or(false);

        match (ctrl, shift, alt, keyval) {
            (true, false, false, Key::t) => { self.open_tab(&self.settings().home_page.clone(), true); stop }
            (true, false, false, Key::w) => {
                if let Some(t) = self.current_tab() { self.close_tab_by_id(t.id); }
                stop
            }
            (true, true, false, Key::T) => { self.reopen_closed(); stop }
            (true, false, false, Key::Tab) | (true, false, false, Key::Page_Down) => { self.cycle_tab(1); stop }
            (true, true, false, Key::ISO_Left_Tab) | (true, false, false, Key::Page_Up) => { self.cycle_tab(-1); stop }
            (false, false, true, Key::Left) => { self.go_back(); stop }
            (false, false, true, Key::Right) => { self.go_forward(); stop }
            (false, false, true, Key::Home) => {
                if let Some(t) = self.current_tab() { self.navigate(&t, &self.settings().home_page.clone()); }
                stop
            }
            (true, false, false, Key::l) | (false, false, false, Key::F6) => {
                self.omnibox.grab_focus();
                self.omnibox.select_region(0, -1);
                stop
            }
            (true, false, false, Key::r) | (false, false, false, Key::F5) => { self.reload_or_stop(); stop }
            (false, false, false, Key::Escape) => {
                if self.find_bar.is_visible() {
                    self.close_find();
                } else if self.suggest_box.is_visible() {
                    self.hide_suggestions();
                } else if let Some(t) = self.current_tab() {
                    if t.loading.get() { self.reload_or_stop(); }
                }
                stop
            }
            (true, false, false, Key::f) => { self.open_find(); stop }
            (true, false, false, Key::plus) | (true, false, false, Key::equal) | (true, true, false, Key::plus) => { self.set_zoom(1); stop }
            (true, false, false, Key::minus) => { self.set_zoom(-1); stop }
            (true, false, false, Key::_0) => { self.set_zoom(0); stop }
            (true, false, false, Key::d) => { self.toggle_bookmark_current(); stop }
            (true, false, false, Key::b) => { self.open_tab("starbish://bookmarks", true); stop }
            (true, true, false, Key::B) => {
                let show = !self.settings().bookmarks_bar;
                self.update_settings(|s| s.bookmarks_bar = show);
                self.refresh_bookmarks_bar();
                stop
            }
            (true, false, false, Key::j) => { self.show_downloads_panel(); stop }
            (true, true, false, Key::N) => { self.confirm_new_identity(); stop }
            (true, true, false, Key::Delete) => { self.confirm_clear_data(); stop }
            (true, false, false, Key::h) => {
                self.toast(shortcuts::HISTORY_NOTE);
                stop
            }
            (true, false, false, Key::comma) => { self.open_tab("starbish://settings", true); stop }
            (true, false, false, k) if (Key::_1..=Key::_9).contains(&k) && !typing => {
                let n = [Key::_1,Key::_2,Key::_3,Key::_4,Key::_5,Key::_6,Key::_7,Key::_8,Key::_9].iter().position(|x| *x == k).unwrap_or(0);
                let tabs = self.tabs.borrow();
                let idx = if n == 8 { tabs.len() - 1 } else { n.min(tabs.len() - 1) };
                if let Some(t) = tabs.get(idx) {
                    let id = t.id;
                    drop(tabs);
                    self.activate_tab_by_id(id);
                }
                stop
            }
            _ => go,
        }
    }

    fn cycle_tab(self: &Rc<Self>, dir: i32) {
        let n = self.tabs.borrow().len();
        if n < 2 { return; }
        let cur = self.active.get() as i32;
        let next = (cur + dir).rem_euclid(n as i32) as usize;
        let id = self.tabs.borrow()[next].id;
        self.activate_tab_by_id(id);
    }

    fn reopen_closed(self: &Rc<Self>) {
        if let Some(url) = self.closed.borrow_mut().pop() {
            self.open_tab(&url, true);
        } else {
            self.toast("No hay pestañas cerradas que reabrir");
        }
    }
}

// ---------------------------------------------------------------- paneles

impl App {
    fn popover_for(&self, anchor: &Button, content: &GtkBox) -> Popover {
        let pop = Popover::new();
        pop.set_parent(anchor);
        pop.set_child(Some(content));
        pop.set_has_arrow(false);
        pop.popup();
        pop
    }

    pub fn show_menu_panel(self: &Rc<Self>) {
        let root = GtkBox::new(Orientation::Vertical, 2);
        root.set_size_request(330, -1);
        let title = GtkBox::new(Orientation::Horizontal, 10);
        title.append(&icons::image("sliders", 18));
        title.append(&label("Menú y ajustes", "panel-title"));
        root.append(&title);
        root.append(&gtk4::Separator::new(Orientation::Horizontal));

        let pop_holder: Rc<RefCell<Option<Popover>>> = Rc::new(RefCell::new(None));
        let mut add = |icon: &str, text: &str, shortcut: &str, action: Box<dyn Fn(&Rc<App>)>| {
            let row = menu_row(icon, text, shortcut);
            let a = self.clone();
            let holder = pop_holder.clone();
            row.connect_clicked(move |_| {
                if let Some(p) = holder.borrow().as_ref() { p.popdown(); }
                action(&a);
            });
            root.append(&row);
        };
        add("plus", "Nueva pestaña", "Ctrl+T", Box::new(|a| { a.open_tab(&a.settings().home_page.clone(), true); }));
        add("search", "Buscar en página", "Ctrl+F", Box::new(|a| a.open_find()));
        add("download", "Descargas", "Ctrl+J", Box::new(|a| a.show_downloads_panel()));
        add("shield", "Escudo Starbish", "", Box::new(|a| a.show_shield_panel()));
        add("star", "Marcadores", "Ctrl+B", Box::new(|a| { a.open_tab("starbish://bookmarks", true); }));
        add("sliders", "Ajustes", "Ctrl+,", Box::new(|a| { a.open_tab("starbish://settings", true); }));
        add("keyboard", "Atajos de teclado", "", Box::new(|a| { a.open_tab("starbish://shortcuts", true); }));

        root.append(&gtk4::Separator::new(Orientation::Horizontal));
        // Zoom
        let zoom_row = GtkBox::new(Orientation::Horizontal, 8);
        zoom_row.append(&icons::image("zoom", 17));
        let zl = label("Zoom", "");
        zl.set_hexpand(true);
        zoom_row.append(&zl);
        let minus = icon_button("minus", "Alejar", "icon-btn-sm");
        let pct = label(&format!("{}%", (self.current_tab().map(|t| t.zoom.get()).unwrap_or(1.0) * 100.0).round() as i32), "");
        let plus = icon_button("plus", "Acercar", "icon-btn-sm");
        {
            let a = self.clone();
            let pct2 = pct.clone();
            minus.connect_clicked(move |_| {
                a.set_zoom(-1);
                pct2.set_text(&format!("{}%", (a.current_tab().map(|t| t.zoom.get()).unwrap_or(1.0) * 100.0).round() as i32));
            });
            let a = self.clone();
            let pct2 = pct.clone();
            plus.connect_clicked(move |_| {
                a.set_zoom(1);
                pct2.set_text(&format!("{}%", (a.current_tab().map(|t| t.zoom.get()).unwrap_or(1.0) * 100.0).round() as i32));
            });
        }
        zoom_row.append(&minus);
        zoom_row.append(&pct);
        zoom_row.append(&plus);
        root.append(&zoom_row);

        // Switches
        for (text, initial, kind) in [
            ("Escudo encendido", self.settings().shield_enabled, 0),
            ("Barra de marcadores", self.settings().bookmarks_bar, 1),
        ] {
            let row = GtkBox::new(Orientation::Horizontal, 8);
            let l = label(text, "");
            l.set_hexpand(true);
            row.append(&l);
            let sw = Switch::new();
            sw.set_active(initial);
            sw.set_valign(gtk4::Align::Center);
            let a = self.clone();
            sw.connect_state_set(move |_, state| {
                if kind == 0 {
                    a.set_shield_enabled(state);
                } else {
                    a.update_settings(|s| s.bookmarks_bar = state);
                    a.refresh_bookmarks_bar();
                }
                gtk4::glib::Propagation::Proceed
            });
            row.append(&sw);
            root.append(&row);
        }

        root.append(&gtk4::Separator::new(Orientation::Horizontal));
        add("trash", "Borrar datos de la sesión", "Ctrl+Shift+Del", Box::new(|a| a.confirm_clear_data()));
        add("identity", "Nueva Identidad", "Ctrl+Shift+N", Box::new(|a| a.confirm_new_identity()));
        let foot = GtkBox::new(Orientation::Horizontal, 8);
        foot.append(&icons::brand_image(18));
        foot.append(&label(&format!("Starbish {VERSION} · Rust + WebKitGTK · GPL-3.0"), "dim small"));
        root.append(&foot);

        let pop = self.popover_for(&self.menu_btn.clone(), &root);
        *pop_holder.borrow_mut() = Some(pop);
    }

    pub fn show_shield_panel(self: &Rc<Self>) {
        let root = GtkBox::new(Orientation::Vertical, 10);
        root.set_size_request(340, -1);
        let head = GtkBox::new(Orientation::Horizontal, 10);
        head.append(&icons::image("shield", 18));
        let t = label("Escudo", "panel-title");
        t.set_hexpand(true);
        head.append(&t);
        let enabled = self.settings().shield_enabled;
        head.append(&label(
            if enabled { "● Protección activa" } else { "○ Protección apagada" },
            if enabled { "success small" } else { "dim small" },
        ));
        root.append(&head);

        let stats = self.stats.borrow().clone();
        let cards = GtkBox::new(Orientation::Horizontal, 8);
        for (num, name) in [(stats.total, "TOTAL"), (stats.ads, "ANUNCIOS"), (stats.trackers, "RASTREO")] {
            let card = GtkBox::new(Orientation::Vertical, 2);
            card.add_css_class("stat-card");
            card.set_hexpand(true);
            card.append(&label(&num.to_string(), "stat-num"));
            card.append(&label(name, "stat-label"));
            cards.append(&card);
        }
        root.append(&cards);

        let domain = self.current_tab().map(|t| url::domain_of(&t.url())).unwrap_or_default();
        if !domain.is_empty() {
            let site = self.site_stats.borrow().get(&domain).cloned().unwrap_or_default();
            root.append(&label(
                &format!("En {domain}: {} bloqueados en esta sesión", site.total),
                "muted small",
            ));
            let row = GtkBox::new(Orientation::Horizontal, 8);
            let l = label(&format!("Escudo en {domain}"), "");
            l.set_hexpand(true);
            row.append(&l);
            let sw = Switch::new();
            sw.set_active(!self.allowlist.borrow().contains(&domain));
            sw.set_valign(gtk4::Align::Center);
            let a = self.clone();
            let d = domain.clone();
            sw.connect_state_set(move |_, state| {
                if state {
                    a.allowlist.borrow_mut().remove(&d);
                } else {
                    a.allowlist.borrow_mut().insert(d.clone());
                }
                a.compile_shield_filter();
                if let Some(tab) = a.current_tab() {
                    if !tab.is_internal() { tab.web.reload(); }
                }
                gtk4::glib::Propagation::Proceed
            });
            row.append(&sw);
            root.append(&row);
        }

        let desc = label(
            "Listas EasyList y EasyPrivacy compiladas en el filtro de contenido de WebKit, más reglas propias. El contador registra los recursos de anuncios/rastreo detectados; WebKit bloquea sin reportar cada uno.",
            "muted small",
        );
        desc.set_wrap(true);
        desc.set_max_width_chars(46);
        root.append(&desc);

        let row = GtkBox::new(Orientation::Horizontal, 8);
        let l = label("Escudo encendido", "");
        l.set_hexpand(true);
        row.append(&l);
        let sw = Switch::new();
        sw.set_active(enabled);
        sw.set_valign(gtk4::Align::Center);
        let a = self.clone();
        sw.connect_state_set(move |_, state| {
            a.set_shield_enabled(state);
            gtk4::glib::Propagation::Proceed
        });
        row.append(&sw);
        root.append(&row);

        self.popover_for(&self.shield_btn.clone(), &root);
    }

    pub fn show_tab_menu(self: &Rc<Self>, tab_id: u64, _x: f64, _y: f64) {
        let Some(tab) = self.tabs.borrow().iter().find(|t| t.id == tab_id).cloned() else { return };
        let root = GtkBox::new(Orientation::Vertical, 2);
        root.set_size_request(280, -1);
        let holder: Rc<RefCell<Option<Popover>>> = Rc::new(RefCell::new(None));
        let mut add = |icon: &str, text: &str, action: Box<dyn Fn(&Rc<App>, &Rc<Tab>)>| {
            let row = menu_row(icon, text, "");
            let a = self.clone();
            let t = tab.clone();
            let h = holder.clone();
            row.connect_clicked(move |_| {
                if let Some(p) = h.borrow().as_ref() { p.popdown(); }
                action(&a, &t);
            });
            root.append(&row);
        };
        add("plus", "Nueva pestaña", Box::new(|a, _| { a.open_tab(&a.settings().home_page.clone(), true); }));
        add("copy", "Duplicar pestaña", Box::new(|a, t| { a.open_tab(&t.url(), true); }));
        add("pin", if tab.pinned.get() { "Desfijar pestaña" } else { "Fijar pestaña" }, Box::new(|a, t| {
            t.pinned.set(!t.pinned.get());
            a.sort_pinned_first();
            a.refresh_tabs_ui();
        }));
        add("reload", "Recargar", Box::new(|a, t| {
            a.activate_tab_by_id(t.id);
            a.reload_or_stop();
        }));
        root.append(&gtk4::Separator::new(Orientation::Horizontal));
        add("x", "Cerrar pestaña", Box::new(|a, t| a.close_tab_by_id(t.id)));
        add("x", "Cerrar las demás", Box::new(|a, t| {
            let ids: Vec<u64> = a.tabs.borrow().iter().map(|x| x.id).filter(|id| *id != t.id).collect();
            for id in ids { a.close_tab_by_id(id); }
        }));
        add("x", "Cerrar las de la derecha", Box::new(|a, t| {
            let ids: Vec<u64> = {
                let tabs = a.tabs.borrow();
                let pos = tabs.iter().position(|x| x.id == t.id).unwrap_or(0);
                tabs.iter().skip(pos + 1).map(|x| x.id).collect()
            };
            for id in ids { a.close_tab_by_id(id); }
        }));
        let pop = self.popover_for(&tab.tab_btn.clone(), &root);
        *holder.borrow_mut() = Some(pop);
    }

    fn sort_pinned_first(&self) {
        let mut tabs = self.tabs.borrow_mut();
        tabs.sort_by_key(|t| if t.pinned.get() { 0 } else { 1 });
        drop(tabs);
        let order: Vec<Button> = self.tabs.borrow().iter().map(|t| t.tab_btn.clone()).collect();
        for b in &order { self.tabs_box.remove(b); }
        for b in &order { self.tabs_box.append(b); }
        if let Some(name) = self.stack.visible_child_name() {
            if let Some(id) = name.strip_prefix("tab-").and_then(|s| s.parse::<u64>().ok()) {
                if let Some(i) = self.tabs.borrow().iter().position(|t| t.id == id) {
                    self.active.set(i);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- descargas

impl App {
    fn hook_downloads(self: &Rc<Self>, session: &webkit6::NetworkSession) {
        let a = self.clone();
        session.connect_download_started(move |_, download| {
            a.on_download_started(download.clone());
        });
    }

    fn on_download_started(self: &Rc<Self>, download: webkit6::Download) {
        let uri = download
            .request()
            .and_then(|r| r.uri())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        let item = Rc::new(DownloadItem {
            id,
            filename: "descarga".to_string(),
            url: uri,
            path: downloads_dir(),
            progress: Cell::new(0.0),
            state: RefCell::new(DlState::Running),
            dl: RefCell::new(Some(download.clone())),
        });
        // Nombre y destino cuando WebKit los decide
        {
            let item2 = item.clone();
            let a = self.clone();
            download.connect_decide_destination(move |dl, suggested| {
                let name = if suggested.is_empty() { "descarga".to_string() } else { suggested.to_string() };
                let mut path = downloads_dir().join(&name);
                let mut n = 1;
                while path.exists() {
                    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or(name.clone());
                    let ext = path.extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default();
                    path = downloads_dir().join(format!("{stem} ({n}){ext}"));
                    n += 1;
                }
                dl.set_destination(&path.to_string_lossy());
                dl.set_allow_overwrite(false);
                // Guardar nombre/ruta en una copia mutable vía interior:
                // DownloadItem es inmutable en nombre, así que se registra
                // un item nuevo con los datos reales.
                let real = Rc::new(DownloadItem {
                    id: item2.id,
                    filename: name,
                    url: item2.url.clone(),
                    path: path.clone(),
                    progress: Cell::new(0.0),
                    state: RefCell::new(DlState::Running),
                    dl: RefCell::new(Some(dl.clone())),
                });
                a.downloads.borrow_mut().retain(|d| d.id != item2.id);
                a.downloads.borrow_mut().insert(0, real.clone());
                a.wire_download_item(&real, dl);
                a.refresh_downloads_badge();
                a.toast("Descarga iniciada");
                true
            });
        }
        self.downloads.borrow_mut().insert(0, item);
        self.refresh_downloads_badge();
    }

    fn wire_download_item(self: &Rc<Self>, item: &Rc<DownloadItem>, download: &webkit6::Download) {
        let it = item.clone();
        download.connect_received_data(move |dl, _len| {
            it.progress.set(dl.estimated_progress());
        });
        let it = item.clone();
        let a = self.clone();
        download.connect_finished(move |_| {
            if *it.state.borrow() == DlState::Running {
                *it.state.borrow_mut() = DlState::Done;
                it.progress.set(1.0);
                a.toast(&format!("Descargado: {}", it.filename));
            }
            a.refresh_downloads_badge();
        });
        let it = item.clone();
        let a = self.clone();
        download.connect_failed(move |_, error| {
            *it.state.borrow_mut() = DlState::Failed;
            a.toast(&format!("Descarga falló: {}", error.message()));
            a.refresh_downloads_badge();
        });
    }

    fn refresh_downloads_badge(&self) {
        let running = self.downloads.borrow().iter()
            .filter(|d| *d.state.borrow() == DlState::Running).count();
        self.downloads_badge.set_visible(running > 0);
        self.downloads_badge.set_text(&running.to_string());
    }

    pub fn show_downloads_panel(self: &Rc<Self>) {
        let root = GtkBox::new(Orientation::Vertical, 8);
        root.set_size_request(380, -1);
        let head = GtkBox::new(Orientation::Horizontal, 10);
        head.append(&icons::image("download", 18));
        let t = label("Descargas", "panel-title");
        t.set_hexpand(true);
        head.append(&t);
        if !self.downloads.borrow().is_empty() {
            let clear = Button::with_label("Limpiar lista");
            clear.add_css_class("ghost");
            let a = self.clone();
            clear.connect_clicked(move |_| {
                a.downloads.borrow_mut().retain(|d| *d.state.borrow() == DlState::Running);
                a.refresh_downloads_badge();
                a.toast("Lista de descargas limpia");
            });
            head.append(&clear);
        }
        root.append(&head);

        if self.downloads.borrow().is_empty() {
            let empty = label("Todavía no has descargado nada en esta sesión.", "muted small");
            empty.set_wrap(true);
            root.append(&empty);
        }
        for item in self.downloads.borrow().clone() {
            let card = GtkBox::new(Orientation::Vertical, 6);
            card.add_css_class("stat-card");
            let row = GtkBox::new(Orientation::Horizontal, 10);
            row.append(&icons::image("file", 18));
            let texts = GtkBox::new(Orientation::Vertical, 1);
            texts.set_hexpand(true);
            let name = label(&item.filename, "row-title");
            name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            texts.append(&name);
            let state_text = match *item.state.borrow() {
                DlState::Running => format!("Descargando… {}%", (item.progress.get() * 100.0).round() as i32),
                DlState::Done => "Completada".to_string(),
                DlState::Failed => "Falló".to_string(),
                DlState::Cancelled => "Cancelada".to_string(),
            };
            texts.append(&label(&state_text, "dim small"));
            row.append(&texts);
            card.append(&row);
            if *item.state.borrow() == DlState::Running {
                let bar = ProgressBar::new();
                bar.set_fraction(item.progress.get());
                card.append(&bar);
            }
            let actions = GtkBox::new(Orientation::Horizontal, 6);
            let a = self.clone();
            let it = item.clone();
            let open = Button::with_label("Abrir");
            open.add_css_class("ghost");
            open.set_sensitive(*item.state.borrow() == DlState::Done);
            open.connect_clicked(move |_| a.open_path(&it.path));
            actions.append(&open);
            let a = self.clone();
            let it = item.clone();
            let folder = Button::with_label("Carpeta");
            folder.add_css_class("ghost");
            folder.connect_clicked(move |_| {
                if let Some(parent) = it.path.parent() { a.open_path(parent); }
            });
            actions.append(&folder);
            let a = self.clone();
            let it = item.clone();
            let copy = Button::with_label("Copiar enlace");
            copy.add_css_class("ghost");
            copy.connect_clicked(move |_| {
                a.window.clipboard().set_text(&it.url);
                a.toast("Enlace copiado");
            });
            actions.append(&copy);
            if matches!(*item.state.borrow(), DlState::Failed | DlState::Cancelled) {
                let a = self.clone();
                let it = item.clone();
                let retry = Button::with_label("Reintentar");
                retry.add_css_class("ghost");
                retry.connect_clicked(move |_| {
                    a.session.borrow().download_uri(&it.url);
                });
                actions.append(&retry);
            }
            if *item.state.borrow() == DlState::Running {
                let it = item.clone();
                let cancel = Button::with_label("Cancelar");
                cancel.add_css_class("ghost");
                cancel.connect_clicked(move |_| {
                    if let Some(dl) = it.dl.borrow().as_ref() { dl.cancel(); }
                    *it.state.borrow_mut() = DlState::Cancelled;
                });
                actions.append(&cancel);
            }
            let a = self.clone();
            let it = item.clone();
            let remove = icon_button("trash", "Quitar de la lista", "icon-btn-sm");
            remove.connect_clicked(move |_| {
                a.downloads.borrow_mut().retain(|d| d.id != it.id);
                a.refresh_downloads_badge();
            });
            actions.append(&remove);
            card.append(&actions);
            root.append(&card);
        }
        let scroll = ScrolledWindow::new();
        scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        scroll.set_max_content_height(460);
        scroll.set_propagate_natural_height(true);
        scroll.set_child(Some(&root));
        let wrap = GtkBox::new(Orientation::Vertical, 0);
        wrap.append(&scroll);
        self.popover_for(&self.downloads_btn.clone(), &wrap);
    }

    pub fn open_path(&self, path: &std::path::Path) {
        let uri = format!("file://{}", path.to_string_lossy());
        let _ = gtk4::gio::AppInfo::launch_default_for_uri(&uri, None::<&gtk4::gio::AppLaunchContext>);
    }
}

// ---------------------------------------------------------- escudo/rewards

impl App {
    pub fn set_shield_enabled(self: &Rc<Self>, enabled: bool) {
        self.update_settings(|s| s.shield_enabled = enabled);
        self.apply_shield_filter();
        self.toast(if enabled { "Escudo encendido" } else { "Escudo apagado" });
        self.refresh_chrome();
    }

    fn apply_shield_filter(&self) {
        let enabled = self.settings().shield_enabled;
        for tab in self.tabs.borrow().iter() {
            tab.manager.remove_all_filters();
            if enabled {
                if let Some(f) = self.filter.borrow().as_ref() {
                    tab.manager.add_filter(f);
                }
            }
        }
    }

    /// Compila las reglas del escudo en el filtro de contenido de WebKit,
    /// excluyendo los dominios con escudo pausado por sitio.
    pub fn compile_shield_filter(self: &Rc<Self>) {
        let gen = self.filter_gen.get() + 1;
        self.filter_gen.set(gen);
        let mut json = self.shield.lock().map(|s| s.webkit_rules_json()).unwrap_or_else(|_| "[]".to_string());
        if !self.allowlist.borrow().is_empty() {
            if let Ok(mut rules) = serde_json::from_str::<Vec<serde_json::Value>>(&json) {
                let allow = self.allowlist.borrow().clone();
                rules.retain(|rule| {
                    let filter = rule["trigger"]["url-filter"].as_str().unwrap_or("");
                    !allow.iter().any(|d| filter.contains(&d.replace('.', "\\.")) || filter.contains(d.as_str()))
                });
                // Regla de excepción por dominio pausado al final
                for domain in &allow {
                    rules.push(serde_json::json!({
                        "trigger": {"url-filter": ".*", "if-domain": [format!("*{domain}")]},
                        "action": {"type": "ignore-previous-rules"}
                    }));
                }
                json = serde_json::to_string(&rules).unwrap_or(json);
            }
        }
        let store = self.filter_store.clone();
        let a = self.clone();
        gtk4::glib::MainContext::default().spawn_local(async move {
            let identifier = format!("starbish-shield-{gen}");
            let bytes = gtk4::glib::Bytes::from(json.as_bytes());
            match store.save_future(&identifier, &bytes).await {
                Ok(filter) => {
                    if a.filter_gen.get() == gen {
                        *a.filter.borrow_mut() = Some(filter);
                        a.apply_shield_filter();
                    }
                }
                Err(e) => eprintln!("[Starbish] compilar filtro escudo: {e}"),
            }
        });
    }

    fn fetch_shield_lists_async(self: &Rc<Self>) {
        let shield = self.shield.clone();
        let dir = cache_dir().join("lists");
        let (tx, rx) = async_channel::bounded::<Result<usize, String>>(1);
        std::thread::spawn(move || {
            let result = {
                let mut guard = shield.lock().unwrap_or_else(|e| e.into_inner());
                guard.fetch_lists(&dir)
            };
            let _ = tx.send_blocking(result);
        });
        let a = self.clone();
        gtk4::glib::MainContext::default().spawn_local(async move {
            match rx.recv().await {
                Ok(Ok(n)) => {
                    eprintln!("[Starbish] listas del escudo: {n} reglas");
                    a.compile_shield_filter();
                }
                Ok(Err(e)) => eprintln!("[Starbish] listas del escudo: {e} (reglas semilla activas)"),
                Err(_) => {}
            }
        });
    }

    pub fn ensure_rewards_session(self: &Rc<Self>) {
        if self.rewards_session.borrow().is_some() {
            return;
        }
        let base = data_dir().join("rewards");
        let data = base.join("data");
        let cache = base.join("cache");
        let _ = std::fs::create_dir_all(&data);
        let _ = std::fs::create_dir_all(&cache);
        let session = webkit6::NetworkSession::new(
            Some(data.to_string_lossy().as_ref()),
            Some(cache.to_string_lossy().as_ref()),
        );
        session.set_itp_enabled(true);
        if let Some(cm) = session.cookie_manager() {
            cm.set_accept_policy(webkit6::CookieAcceptPolicy::Always);
        }
        self.hook_downloads(&session);
        *self.rewards_session.borrow_mut() = Some(session);
    }

    pub fn rewards_active(&self) -> bool {
        self.settings().rewards_enabled && self.rewards_signed.get()
    }

    pub fn rewards_cookie_header(&self) -> Option<String> {
        if self.rewards_active() {
            self.rewards_cookie.borrow().clone()
        } else {
            None
        }
    }

    /// Lee cookies de la sesión Rewards pa' saber si hay sesión Microsoft
    /// y construir la cabecera Cookie de las búsquedas que suman puntos.
    pub fn refresh_rewards_state(self: &Rc<Self>) {
        if !self.settings().rewards_enabled {
            self.rewards_signed.set(false);
            *self.rewards_cookie.borrow_mut() = None;
            return;
        }
        self.ensure_rewards_session();
        let Some(session) = self.rewards_session.borrow().clone() else { return };
        let Some(cm) = session.cookie_manager() else { return };
        let a = self.clone();
        gtk4::glib::MainContext::default().spawn_local(async move {
            let mut header_parts: Vec<String> = Vec::new();
            let mut signed = false;
            for uri in ["https://www.bing.com/", "https://rewards.bing.com/"] {
                if let Ok(cookies) = cm.cookies_future(uri).await {
                    for mut cookie in cookies {
                        let name = cookie.name().map(|s| s.to_string()).unwrap_or_default();
                        let value = cookie.value().map(|s| s.to_string()).unwrap_or_default();
                        let domain = cookie.domain().map(|s| s.to_string()).unwrap_or_default();
                        if rewards::is_auth_cookie_name(&name)
                            && !value.is_empty()
                            && is_microsoft_domain(&domain)
                        {
                            signed = true;
                        }
                        let pair = format!("{name}={value}");
                        if !name.is_empty() && !header_parts.contains(&pair) {
                            header_parts.push(pair);
                        }
                    }
                }
            }
            a.rewards_signed.set(signed);
            *a.rewards_cookie.borrow_mut() = if signed && !header_parts.is_empty() {
                Some(header_parts.join("; "))
            } else {
                None
            };
            if signed {
                a.fetch_rewards_points();
            }
            a.refresh_current_internal();
        });
    }

    fn fetch_rewards_points(self: &Rc<Self>) {
        let Some(cookie) = self.rewards_cookie.borrow().clone() else { return };
        let (tx, rx) = async_channel::bounded::<rewards::RewardsPoints>(1);
        std::thread::spawn(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
                .timeout_global(Some(std::time::Duration::from_secs(12)))
                .http_status_as_error(false)
                .build()
                .into();
            let points = agent
                .get(rewards::REWARDS_HOME_URL)
                .header("User-Agent", search::BING_UA)
                .header("Cookie", &cookie)
                .call()
                .ok()
                .and_then(|mut r| r.body_mut().read_to_string().ok())
                .map(|html| rewards::parse_points(&html))
                .unwrap_or_default();
            let _ = tx.send_blocking(points);
        });
        let a = self.clone();
        gtk4::glib::MainContext::default().spawn_local(async move {
            if let Ok(points) = rx.recv().await {
                *a.rewards_points.borrow_mut() = points;
                a.refresh_current_internal();
            }
        });
    }

    pub fn rewards_login(self: &Rc<Self>) {
        self.update_settings(|s| s.rewards_enabled = true);
        self.ensure_rewards_session();
        self.open_tab_session(rewards::REWARDS_LOGIN_URL, true, true);
        self.toast("Inicia sesión en la página real de Microsoft");
    }

    pub fn rewards_open(self: &Rc<Self>) {
        self.ensure_rewards_session();
        self.open_tab_session(rewards::REWARDS_HOME_URL, true, true);
    }

    pub fn rewards_logout(self: &Rc<Self>) {
        let a = self.clone();
        self.confirm_dialog(
            "Cerrar sesión Rewards",
            "Se borra la sesión de Microsoft guardada en Starbish y se apaga el modo Rewards. Los puntos ya ganados quedan en tu cuenta.",
            "Cerrar y borrar",
            "Cancelar",
            move |ok| {
                if !ok { return; }
                a.do_rewards_wipe();
                a.toast("Sesión Rewards borrada");
                a.refresh_current_internal();
            },
        );
    }

    fn do_rewards_wipe(self: &Rc<Self>) {
        self.update_settings(|s| s.rewards_enabled = false);
        self.rewards_signed.set(false);
        *self.rewards_cookie.borrow_mut() = None;
        *self.rewards_points.borrow_mut() = rewards::RewardsPoints::default();
        if let Some(session) = self.rewards_session.borrow_mut().take() {
            if let Some(wdm) = session.website_data_manager() {
                wdm.clear(webkit6::WebsiteDataTypes::ALL, gtk4::glib::TimeSpan(0), None::<&gtk4::gio::Cancellable>, |_| {});
            }
        }
        let base = data_dir().join("rewards");
        let _ = std::fs::remove_dir_all(&base);
        // Cerrar pestañas Rewards: su sesión ya no existe
        let ids: Vec<u64> = self.tabs.borrow().iter().filter(|t| t.rewards).map(|t| t.id).collect();
        for id in ids {
            self.close_tab_by_id(id);
        }
    }

    pub fn rewards_status_text(&self) -> String {
        match rewards::state(self.settings().rewards_enabled, self.rewards_signed.get()) {
            rewards::RewardsState::Off => "Apagado · búsqueda anónima".to_string(),
            rewards::RewardsState::OnNoSession => "Activo · sin sesión Microsoft".to_string(),
            rewards::RewardsState::SignedIn => {
                let p = self.rewards_points.borrow();
                match (p.points, p.daily_done, p.daily_total) {
                    (Some(points), Some(done), Some(total)) => {
                        format!("Sesión iniciada · {points} puntos · hoy {done}/{total}")
                    }
                    (Some(points), _, _) => format!("Sesión iniciada · {points} puntos"),
                    _ => "Sesión Microsoft iniciada".to_string(),
                }
            }
        }
    }

    // ------------------------------------------------------ identidad/datos

    pub fn confirm_new_identity(self: &Rc<Self>) {
        let a = self.clone();
        self.confirm_dialog(
            "Nueva Identidad",
            "Se cierran las pestañas y se empieza con una sesión limpia: sin cookies ni datos de sitios. Marcadores, ajustes y la sesión Rewards (si la activaste) se quedan.",
            "Nueva Identidad",
            "Cancelar",
            move |ok| {
                if ok { a.new_identity(); }
            },
        );
    }

    fn new_identity(self: &Rc<Self>) {
        // Sesión efímera nueva: la anterior se suelta y WebKit olvida todo
        *self.session.borrow_mut() = make_session();
        self.hook_downloads(&self.session.borrow().clone());
        self.permissions.borrow_mut().clear();
        *self.stats.borrow_mut() = ShieldStats::default();
        self.site_stats.borrow_mut().clear();
        self.allowlist.borrow_mut().clear();
        self.search_engine.clear_cache();
        self.closed.borrow_mut().clear();
        // Cerrar todas las pestañas menos una nueva de inicio
        let ids: Vec<u64> = self.tabs.borrow().iter().map(|t| t.id).collect();
        self.open_tab(url::NEWTAB_URL, true);
        for id in ids {
            self.close_tab_by_id(id);
        }
        self.compile_shield_filter();
        self.toast("Nueva Identidad: sesión limpia");
        self.refresh_chrome();
    }

    pub fn confirm_clear_data(self: &Rc<Self>) {
        let a = self.clone();
        self.confirm_dialog(
            "Borrar datos de la sesión",
            "Se borran cookies, caché y datos de sitios de esta sesión, y también la sesión Microsoft Rewards si la activaste. Marcadores y ajustes se quedan.",
            "Borrar datos",
            "Cancelar",
            move |ok| {
                if ok { a.clear_data(); }
            },
        );
    }

    fn clear_data(self: &Rc<Self>) {
        if let Some(wdm) = self.session.borrow().website_data_manager() {
            wdm.clear(webkit6::WebsiteDataTypes::ALL, gtk4::glib::TimeSpan(0), None::<&gtk4::gio::Cancellable>, |_| {});
        }
        self.do_rewards_wipe();
        self.permissions.borrow_mut().clear();
        *self.stats.borrow_mut() = ShieldStats::default();
        self.site_stats.borrow_mut().clear();
        self.search_engine.clear_cache();
        self.toast("Datos de la sesión borrados");
        self.refresh_chrome();
        self.refresh_current_internal();
    }
}

fn is_microsoft_domain(domain: &str) -> bool {
    let d = domain.trim_start_matches('.').to_lowercase();
    ["bing.com", "microsoft.com", "live.com", "microsoftonline.com"]
        .iter()
        .any(|base| d == *base || d.ends_with(&format!(".{base}")))
}

// ------------------------------------------------------------------- main

fn main() {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(|gtk_app| {
        // CSS de tokens Starbish
        let provider = gtk4::CssProvider::new();
        provider.load_from_string(style::CSS);
        if let Some(display) = gtk4::gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        let starbish = App::build(gtk_app);
        let home = std::env::var("STARBISH_OPEN")
            .unwrap_or_else(|_| starbish.settings().home_page.clone());
        starbish.open_tab(&home, true);
        starbish.window.present();
        
        if let Ok(ms) = std::env::var("STARBISH_QUIT_AFTER_MS") {
            if let Ok(ms) = ms.parse::<u64>() {
                let gtk_app = gtk_app.clone();
                gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(ms), move || {
                    gtk_app.quit();
                });
            }
        }
        // Mantener viva la app mientras corre el bucle GTK
        std::mem::forget(starbish);
    });
    app.run();
}
