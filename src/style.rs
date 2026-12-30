//! Tokens de diseño Starbish (docs/DESIGN.md) como CSS de GTK4.
//! La UI es 100% Rust (widgets GTK); esto solo es la hoja de estilo,
//! equivalente a los tokens de la 1.8: navy profundo, azul orca,
//! superficies en capas, hairlines, radios 8/11/14, sin glows.

pub const CSS: &str = r#"
* { font-family: "Inter", "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif; }
window { background: #070b14; color: #f2f6ff; }
label { color: #f2f6ff; }
.muted { color: #a9bcd8; }
.dim { color: #8499b8; }
.accent { color: #7db3ec; }
.success { color: #34d399; }
.danger-text { color: #fb7185; }
.small { font-size: 12px; }
.tiny { font-size: 11px; }

/* ---------- Chrome ---------- */
.chrome { background: #0b1120; }
.tabsbar { background: #0b1120; padding: 5px 10px 0 10px; }
.toolbar { background: #101827; padding: 7px 10px; border-bottom: 1px solid rgba(148,184,255,.24); }
.bookmarksbar { background: #101827; padding: 2px 10px 6px 10px; border-bottom: 1px solid rgba(148,184,255,.13); }

button.icon-btn {
  min-width: 38px; min-height: 38px; padding: 0;
  background: rgba(19,30,51,.55); border: 1px solid rgba(148,184,255,.10);
  border-radius: 11px; color: #c7d8f2;
  box-shadow: inset 0 1px 0 rgba(255,255,255,.04);
}
button.icon-btn:hover { background: #1b2942; color: #ffffff; border-color: rgba(148,184,255,.24); }
button.icon-btn:active { background: rgba(47,123,255,.20); }
button.icon-btn:disabled { opacity: .32; }
button.icon-btn.active { background: rgba(47,123,255,.16); color: #7db3ec; border-color: rgba(125,179,236,.45); }
button.icon-btn.danger:hover { color: #fb7185; border-color: rgba(251,113,133,.4); }
button.icon-btn-sm { min-width: 30px; min-height: 30px; border-radius: 9px; background: transparent; border-color: transparent; box-shadow: none; }
button.icon-btn-sm:hover { background: #1b2942; }

.badge {
  background: #2f7bff; color: #ffffff; border-radius: 999px;
  font-size: 10px; font-weight: 700; padding: 1px 6px; min-width: 14px;
}

/* Pestañas */
.tab {
  min-height: 38px; padding: 0 8px 0 12px;
  background: rgba(19,30,51,.55); color: #a9bcd8;
  border: 1px solid transparent; border-bottom: none;
  border-radius: 11px 11px 0 0; font-size: 12.5px;
}
.tab:hover { background: rgba(24,38,66,.9); color: #f2f6ff; }
.tab.active { background: #101827; color: #ffffff; font-weight: 600; border-color: rgba(148,184,255,.20); box-shadow: inset 0 2px 0 #2f7bff; }
.tab .tab-close { min-width: 22px; min-height: 22px; padding: 0; border-radius: 6px; background: transparent; border: none; color: #8499b8; }
.tab .tab-close:hover { background: rgba(251,113,133,.18); color: #fb7185; }
.tab.pinned { padding: 0 10px; }

/* Omnibox pill */
.omnibox {
  background: #0d1524; border: 1px solid rgba(148,184,255,.22); border-radius: 999px;
  padding: 2px 6px 2px 14px; min-height: 38px;
  box-shadow: inset 0 1px 3px rgba(0,0,0,.4);
}
.omnibox:focus-within { border-color: #2f7bff; box-shadow: 0 0 0 3px rgba(47,123,255,.22); }
.omnibox entry, .omnibox entry > text { background: transparent; border: none; box-shadow: none; outline: none; color: #f2f6ff; font-size: 13.5px; caret-color: #7db3ec; }
.omnibox entry:focus { outline: none; box-shadow: none; }
.search-chip { background: rgba(47,123,255,.16); color: #7db3ec; border: 1px solid rgba(125,179,236,.35); border-radius: 999px; padding: 3px 10px; font-size: 11.5px; font-weight: 600; }

/* Sugerencias / find / paneles */
.suggest { background: #101827; border-bottom: 1px solid rgba(148,184,255,.24); padding: 6px 10px; }
button.suggest-row { background: transparent; border: none; border-radius: 9px; padding: 7px 12px; color: #dbe7ff; font-size: 13px; }
button.suggest-row:hover, button.suggest-row.selected { background: #1b2942; }
.findbar { background: #141f33; border: 1px solid rgba(148,184,255,.24); border-radius: 12px; padding: 5px 8px; margin: 8px 12px 0 12px; }
.findbar entry { background: #0d1524; border: 1px solid rgba(148,184,255,.2); border-radius: 8px; color: #f2f6ff; padding: 5px 9px; }

popover > contents, .panel {
  background: #111b2e; border: 1px solid rgba(148,184,255,.24); border-radius: 14px;
  box-shadow: 0 10px 28px rgba(0,0,0,.45); padding: 10px;
}
.panel-title { font-size: 14px; font-weight: 700; }
button.menu-row { background: transparent; border: none; border-radius: 9px; padding: 8px 10px; color: #e6efff; font-size: 13px; }
button.menu-row:hover { background: #1b2942; }
.menu-row .shortcut { color: #8499b8; font-size: 11.5px; }
.stat-card { background: #162136; border: 1px solid rgba(148,184,255,.14); border-radius: 11px; padding: 10px 12px; }
.stat-num { font-size: 20px; font-weight: 800; }
.stat-label { font-size: 10px; font-weight: 700; letter-spacing: 1px; color: #8499b8; }
switch { background: #24344f; border-radius: 999px; }
switch:checked { background: #2f7bff; }
switch slider { background: #f2f6ff; border-radius: 999px; }

/* ---------- Páginas internas nativas ---------- */
.page { background: #070b14; }
.page-scroll { background: #070b14; }
.hero-title { font-size: 36px; font-weight: 800; letter-spacing: -.4px; }
.hero-tag { font-size: 14px; color: #93a7c2; }
.big-search {
  background: #0d1524; border: 1px solid rgba(148,184,255,.22); border-radius: 999px;
  padding: 6px 6px 6px 22px; min-height: 54px;
  box-shadow: inset 0 1px 3px rgba(0,0,0,.4), 0 18px 42px rgba(0,0,0,.35);
}
.big-search:focus-within { border-color: #2f7bff; box-shadow: 0 0 0 3px rgba(47,123,255,.22); }
.big-search entry, .big-search entry > text { background: transparent; border: none; box-shadow: none; outline: none; color: #f2f6ff; font-size: 16px; caret-color: #7db3ec; }
button.primary { background: #2f6fd6; color: #ffffff; border: none; border-radius: 999px; padding: 11px 28px; font-size: 14px; font-weight: 700; }
button.primary:hover { background: #3579e0; }
button.primary:active { background: #2a63bd; }
button.ghost { background: #162136; color: #dbe7ff; border: 1px solid rgba(148,184,255,.2); border-radius: 10px; padding: 8px 16px; font-size: 13px; font-weight: 600; }
button.ghost:hover { background: #1b2942; border-color: rgba(125,179,236,.45); }
button.ghost.danger { color: #fb7185; }
button.quick-card {
  background: #101827; border: 1px solid rgba(148,184,255,.14); border-radius: 14px;
  padding: 16px 10px 13px 10px; color: #dbeafe; font-size: 13px; font-weight: 600; min-width: 124px;
}
button.quick-card:hover { background: #141f33; border-color: rgba(125,179,236,.45); }
.qicon { background: rgba(47,123,255,.14); border: 1px solid rgba(148,184,255,.18); border-radius: 12px; padding: 10px; }
.pillar { background: #0d1524; border: 1px solid rgba(148,184,255,.12); border-radius: 13px; padding: 14px 16px; }
.pillar-title { font-size: 13.5px; font-weight: 700; }
.pillar-body { font-size: 12px; color: #8fa5c4; }
.footer-note { font-size: 11.5px; color: #7c90ad; }

/* Resultados */
.search-head { background: #0a101d; border-bottom: 1px solid rgba(148,184,255,.16); padding: 16px 24px 0 24px; }
.brand-word { font-size: 20px; font-weight: 800; }
button.kind-tab { background: transparent; border: none; border-radius: 0; padding: 10px 14px; color: #a9bcd8; font-size: 13.5px; font-weight: 600; box-shadow: none; }
button.kind-tab:hover { color: #ffffff; }
button.kind-tab.active { color: #7db3ec; box-shadow: inset 0 -2px 0 #2f7bff; }
button.chip { background: #101827; border: 1px solid rgba(148,184,255,.2); border-radius: 999px; padding: 6px 14px; color: #c7d8f2; font-size: 12.5px; font-weight: 600; }
button.chip:hover { border-color: rgba(125,179,236,.5); }
button.chip.active { background: #2f7bff; border-color: #2f7bff; color: #ffffff; }
.result-domain { font-size: 13px; color: #e6efff; }
.result-url { font-size: 12px; color: #7c90ad; }
button.result-title { background: transparent; border: none; padding: 0; color: #7db3ec; font-size: 19px; font-weight: 600; box-shadow: none; }
button.result-title:hover { text-decoration: underline; color: #a8ccf5; }
button.result-title label { color: #7db3ec; }
button.result-title:hover label { color: #a8ccf5; }
.result-snippet { font-size: 13.5px; color: #b9c9e2; }
.domain-badge { background: #162136; border: 1px solid rgba(148,184,255,.2); border-radius: 999px; min-width: 26px; min-height: 26px; color: #7db3ec; font-weight: 700; font-size: 12px; }
.featured-card { background: #0d1524; border: 1px solid rgba(125,179,236,.3); border-radius: 14px; padding: 16px 18px; }
button.image-card { background: #101827; border: 1px solid rgba(148,184,255,.14); border-radius: 12px; padding: 6px; }
button.image-card:hover { border-color: rgba(125,179,236,.5); }
.news-card { background: #0d1524; border: 1px solid rgba(148,184,255,.12); border-radius: 13px; padding: 14px 16px; }

/* Ajustes / marcadores / atajos */
.sidebar { background: #0a101d; border-right: 1px solid rgba(148,184,255,.14); padding: 22px 14px; min-width: 208px; }
button.side-row { background: transparent; border: 1px solid transparent; border-radius: 10px; padding: 9px 12px; color: #a9bcd8; font-size: 13.5px; font-weight: 600; }
button.side-row:hover { background: #141f33; color: #ffffff; }
button.side-row.active { background: rgba(47,123,255,.14); border-color: rgba(125,179,236,.35); color: #ffffff; }
.eyebrow { font-size: 11px; font-weight: 800; letter-spacing: 2px; color: #7db3ec; }
.page-title { font-size: 30px; font-weight: 800; }
.card { background: #0d1524; border: 1px solid rgba(148,184,255,.14); border-radius: 14px; padding: 20px 22px; }
.card-title { font-size: 15px; font-weight: 700; }
.row-title { font-size: 13.5px; font-weight: 600; }
.row-desc { font-size: 12.5px; color: #8fa5c4; }
entry.field, .field entry { background: #101827; border: 1px solid rgba(148,184,255,.22); border-radius: 10px; color: #f2f6ff; padding: 8px 12px; caret-color: #7db3ec; }
entry.field:focus { border-color: #2f7bff; box-shadow: 0 0 0 3px rgba(47,123,255,.2); }
dropdown.field > button, .field dropdown > button { background: #101827; border: 1px solid rgba(148,184,255,.22); border-radius: 10px; color: #f2f6ff; padding: 8px 12px; }
.kbd { background: #162136; border: 1px solid rgba(148,184,255,.25); border-bottom-width: 2px; border-radius: 6px; padding: 2px 8px; font-size: 11.5px; font-weight: 600; color: #dbe7ff; }
separator { background: rgba(148,184,255,.13); min-height: 1px; min-width: 1px; }
scrollbar { background: transparent; }
scrollbar slider { background: rgba(148,184,255,.28); border-radius: 999px; min-width: 8px; min-height: 8px; }
scrollbar slider:hover { background: rgba(148,184,255,.45); }
spinner { color: #7db3ec; }
progressbar trough { background: #162136; border-radius: 999px; min-height: 6px; }
progressbar progress { background: #2f7bff; border-radius: 999px; min-height: 6px; }
.toast { background: #1b2942; border: 1px solid rgba(125,179,236,.4); border-radius: 11px; padding: 10px 16px; color: #f2f6ff; font-size: 13px; box-shadow: 0 10px 28px rgba(0,0,0,.45); }
"#;
