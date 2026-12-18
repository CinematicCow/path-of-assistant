//! Bundled Lucide icon catalog (ISC, see `assets/icons/LICENSE`).
//!
//! Generated from `assets/icons/*.svg`; the outer `<svg>` wrapper is replaced by a
//! `<g>` carrying the same paint attributes so each icon keeps its stroke defaults.

use rune::{Color, El, Icon, icon};

/// Every icon in the catalog, ordered by file name.
pub const ALL: &[&Icon] = &[
    &BOOK_OPEN,
    &BOOKMARK_CHECK,
    &CALCULATOR,
    &CHECK,
    &CHEVRON_DOWN,
    &CHEVRON_RIGHT,
    &CIRCLE_CHECK,
    &CLIPBOARD_PASTE,
    &CLIPBOARD,
    &COINS,
    &CROSSHAIR,
    &EXTERNAL_LINK,
    &EYE_OFF,
    &EYE,
    &FOLDER_KANBAN,
    &GRIP_VERTICAL,
    &IMAGE_PLUS,
    &LAYERS,
    &LINK_2,
    &LOADER_CIRCLE,
    &LOCK_OPEN,
    &LOCK,
    &MAP_PIN,
    &MAXIMIZE_2,
    &MESSAGE_SQUARE,
    &MINIMIZE_2,
    &MINUS,
    &NETWORK,
    &PANEL_LEFT,
    &PANEL_RIGHT_OPEN,
    &PLUS,
    &REFRESH_CW,
    &SAVE,
    &SEARCH,
    &SEND,
    &SETTINGS,
    &SHIELD,
    &SPARKLES,
    &SQUARE,
    &SWORDS,
    &TRASH_2,
    &TRIANGLE_ALERT,
    &UNDO_2,
    &WAYPOINTS,
    &X,
];

pub static BOOK_OPEN: Icon = Icon {
    name: "book-open",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M12 7v14" /> <path d="M3 18a1 1 0 0 1-1-1V4a1 1 0"#,
        r#" 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0"#,
        r#" 0-3 3 3 3 0 0 0-3-3z" /></g>"#,
    ),
};

pub static BOOKMARK_CHECK: Icon = Icon {
    name: "bookmark-check",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2Z""#,
        r#" /> <path d="m9 10 2 2 4-4" /></g>"#,
    ),
};

pub static CALCULATOR: Icon = Icon {
    name: "calculator",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><rect width="16" height="20" x="4" y="2" rx="2" /> <line"#,
        r#" x1="8" x2="16" y1="6" y2="6" /> <line x1="16" x2="16" y1="14" y2="18" /> <path"#,
        r#" d="M16 10h.01" /> <path d="M12 10h.01" /> <path d="M8 10h.01" /> <path d="M12"#,
        r#" 14h.01" /> <path d="M8 14h.01" /> <path d="M12 18h.01" /> <path d="M8 18h.01""#,
        r#" /></g>"#,
    ),
};

pub static CHECK: Icon = Icon {
    name: "check",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M20 6 9 17l-5-5" /></g>"#,
    ),
};

pub static CHEVRON_DOWN: Icon = Icon {
    name: "chevron-down",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="m6 9 6 6 6-6" /></g>"#,
    ),
};

pub static CHEVRON_RIGHT: Icon = Icon {
    name: "chevron-right",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="m9 18 6-6-6-6" /></g>"#,
    ),
};

pub static CIRCLE_CHECK: Icon = Icon {
    name: "circle-check",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><circle cx="12" cy="12" r="10" /> <path d="m9 12 2 2 4-4""#,
        r#" /></g>"#,
    ),
};

pub static CLIPBOARD_PASTE: Icon = Icon {
    name: "clipboard-paste",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M15 2H9a1 1 0 0 0-1 1v2c0 .6.4 1 1 1h6c.6 0 1-.4"#,
        r#" 1-1V3c0-.6-.4-1-1-1Z" /> <path d="M8 4H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0"#,
        r#" 0 2-2M16 4h2a2 2 0 0 1 2 2v2M11 14h10" /> <path d="m17 10 4 4-4 4" /></g>"#,
    ),
};

pub static CLIPBOARD: Icon = Icon {
    name: "clipboard",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><rect width="8" height="4" x="8" y="2" rx="1" ry="1" />"#,
        r#" <path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2""#,
        r#" /></g>"#,
    ),
};

pub static COINS: Icon = Icon {
    name: "coins",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><circle cx="8" cy="8" r="6" /> <path d="M18.09 10.37A6 6 0"#,
        r#" 1 1 10.34 18" /> <path d="M7 6h1v4" /> <path d="m16.71 13.88.7.71-2.82 2.82" /></g>"#,
    ),
};

pub static CROSSHAIR: Icon = Icon {
    name: "crosshair",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><circle cx="12" cy="12" r="10" /> <line x1="22" x2="18""#,
        r#" y1="12" y2="12" /> <line x1="6" x2="2" y1="12" y2="12" /> <line x1="12" x2="12""#,
        r#" y1="6" y2="2" /> <line x1="12" x2="12" y1="22" y2="18" /></g>"#,
    ),
};

pub static EXTERNAL_LINK: Icon = Icon {
    name: "external-link",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M15 3h6v6" /> <path d="M10 14 21 3" /> <path"#,
        r#" d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" /></g>"#,
    ),
};

pub static EYE_OFF: Icon = Icon {
    name: "eye-off",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1"#,
        r#" 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49" /> <path d="M14.084 14.158a3 3 0 0"#,
        r#" 1-4.242-4.242" /> <path d="M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1"#,
        r#" 0-.696 10.75 10.75 0 0 1 4.446-5.143" /> <path d="m2 2 20 20" /></g>"#,
    ),
};

pub static EYE: Icon = Icon {
    name: "eye",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1"#,
        r#" 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0" /> <circle cx="12" cy="12""#,
        r#" r="3" /></g>"#,
    ),
};

pub static FOLDER_KANBAN: Icon = Icon {
    name: "folder-kanban",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.93a2 2 0"#,
        r#" 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2Z" /> <path"#,
        r#" d="M8 10v4" /> <path d="M12 10v2" /> <path d="M16 10v6" /></g>"#,
    ),
};

pub static GRIP_VERTICAL: Icon = Icon {
    name: "grip-vertical",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><circle cx="9" cy="12" r="1" /> <circle cx="9" cy="5" r="1""#,
        r#" /> <circle cx="9" cy="19" r="1" /> <circle cx="15" cy="12" r="1" /> <circle cx="15""#,
        r#" cy="5" r="1" /> <circle cx="15" cy="19" r="1" /></g>"#,
    ),
};

pub static IMAGE_PLUS: Icon = Icon {
    name: "image-plus",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M16 5h6" /> <path d="M19 2v6" /> <path d="M21"#,
        r#" 11.5V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h7.5" /> <path d="m21"#,
        r#" 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21" /> <circle cx="9" cy="9" r="2" /></g>"#,
    ),
};

pub static LAYERS: Icon = Icon {
    name: "layers",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0"#,
        r#" 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83z" /> <path d="M2 12a1 1 0"#,
        r#" 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12" /> <path d="M2 17a1"#,
        r#" 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17" /></g>"#,
    ),
};

pub static LINK_2: Icon = Icon {
    name: "link-2",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M9 17H7A5 5 0 0 1 7 7h2" /> <path d="M15 7h2a5 5 0"#,
        r#" 1 1 0 10h-2" /> <line x1="8" x2="16" y1="12" y2="12" /></g>"#,
    ),
};

pub static LOADER_CIRCLE: Icon = Icon {
    name: "loader-circle",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-6.219-8.56" /></g>"#,
    ),
};

pub static LOCK_OPEN: Icon = Icon {
    name: "lock-open",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><rect width="18" height="11" x="3" y="11" rx="2" ry="2" />"#,
        r#" <path d="M7 11V7a5 5 0 0 1 9.9-1" /></g>"#,
    ),
};

pub static LOCK: Icon = Icon {
    name: "lock",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><rect width="18" height="11" x="3" y="11" rx="2" ry="2" />"#,
        r#" <path d="M7 11V7a5 5 0 0 1 10 0v4" /></g>"#,
    ),
};

pub static MAP_PIN: Icon = Icon {
    name: "map-pin",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M20 10c0 4.993-5.539 10.193-7.399 11.799a1 1 0 0"#,
        r#" 1-1.202 0C9.539 20.193 4 14.993 4 10a8 8 0 0 1 16 0" /> <circle cx="12" cy="10""#,
        r#" r="3" /></g>"#,
    ),
};

pub static MAXIMIZE_2: Icon = Icon {
    name: "maximize-2",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><polyline points="15 3 21 3 21 9" /> <polyline points="9 21"#,
        r#" 3 21 3 15" /> <line x1="21" x2="14" y1="3" y2="10" /> <line x1="3" x2="10" y1="21""#,
        r#" y2="14" /></g>"#,
    ),
};

pub static MESSAGE_SQUARE: Icon = Icon {
    name: "message-square",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2"#,
        r#" 0 0 1 2 2z" /></g>"#,
    ),
};

pub static MINIMIZE_2: Icon = Icon {
    name: "minimize-2",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><polyline points="4 14 10 14 10 20" /> <polyline points="20"#,
        r#" 10 14 10 14 4" /> <line x1="14" x2="21" y1="10" y2="3" /> <line x1="3" x2="10""#,
        r#" y1="21" y2="14" /></g>"#,
    ),
};

pub static MINUS: Icon = Icon {
    name: "minus",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M5 12h14" /></g>"#,
    ),
};

pub static NETWORK: Icon = Icon {
    name: "network",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><rect x="16" y="16" width="6" height="6" rx="1" /> <rect"#,
        r#" x="2" y="16" width="6" height="6" rx="1" /> <rect x="9" y="2" width="6" height="6""#,
        r#" rx="1" /> <path d="M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3" /> <path d="M12 12V8""#,
        r#" /></g>"#,
    ),
};

pub static PANEL_LEFT: Icon = Icon {
    name: "panel-left",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><rect width="18" height="18" x="3" y="3" rx="2" /> <path"#,
        r#" d="M9 3v18" /></g>"#,
    ),
};

pub static PANEL_RIGHT_OPEN: Icon = Icon {
    name: "panel-right-open",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><rect width="18" height="18" x="3" y="3" rx="2" /> <path"#,
        r#" d="M15 3v18" /> <path d="m10 15-3-3 3-3" /></g>"#,
    ),
};

pub static PLUS: Icon = Icon {
    name: "plus",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M5 12h14" /> <path d="M12 5v14" /></g>"#,
    ),
};

pub static REFRESH_CW: Icon = Icon {
    name: "refresh-cw",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21"#,
        r#" 8" /> <path d="M21 3v5h-5" /> <path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0"#,
        r#" 1-6.74-2.74L3 16" /> <path d="M8 16H3v5" /></g>"#,
    ),
};

pub static SAVE: Icon = Icon {
    name: "save",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6"#,
        r#" 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z" /> <path d="M17 21v-7a1 1 0"#,
        r#" 0 0-1-1H8a1 1 0 0 0-1 1v7" /> <path d="M7 3v4a1 1 0 0 0 1 1h7" /></g>"#,
    ),
};

pub static SEARCH: Icon = Icon {
    name: "search",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><circle cx="11" cy="11" r="8" /> <path d="m21 21-4.3-4.3""#,
        r#" /></g>"#,
    ),
};

pub static SEND: Icon = Icon {
    name: "send",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M14.536 21.686a.5.5 0 0 0"#,
        r#" .937-.024l6.5-19a.496.496 0 0 0-.635-.635l-19 6.5a.5.5 0 0 0-.024.937l7.93 3.18a2 2"#,
        r#" 0 0 1 1.112 1.11z" /> <path d="m21.854 2.147-10.94 10.939" /></g>"#,
    ),
};

pub static SETTINGS: Icon = Icon {
    name: "settings",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1"#,
        r#" 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73"#,
        r#" 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73"#,
        r#" 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2"#,
        r#" 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2"#,
        r#" 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1"#,
        r#" 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2"#,
        r#" 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" /> <circle cx="12" cy="12" r="3""#,
        r#" /></g>"#,
    ),
};

pub static SHIELD: Icon = Icon {
    name: "shield",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5"#,
        r#" 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51"#,
        r#" 3.81 17 5 19 5a1 1 0 0 1 1 1z" /></g>"#,
    ),
};

pub static SPARKLES: Icon = Icon {
    name: "sparkles",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5"#,
        r#" 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063"#,
        r#" 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437"#,
        r#" 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z" /> <path d="M20 3v4" /> <path d="M22 5h-4""#,
        r#" /> <path d="M4 17v2" /> <path d="M5 18H3" /></g>"#,
    ),
};

pub static SQUARE: Icon = Icon {
    name: "square",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><rect width="18" height="18" x="3" y="3" rx="2" /></g>"#,
    ),
};

pub static SWORDS: Icon = Icon {
    name: "swords",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><polyline points="14.5 17.5 3 6 3 3 6 3 17.5 14.5" /> <line"#,
        r#" x1="13" x2="19" y1="19" y2="13" /> <line x1="16" x2="20" y1="16" y2="20" /> <line"#,
        r#" x1="19" x2="21" y1="21" y2="19" /> <polyline points="14.5 6.5 18 3 21 3 21 6 17.5"#,
        r#" 9.5" /> <line x1="5" x2="9" y1="14" y2="18" /> <line x1="7" x2="4" y1="17" y2="20""#,
        r#" /> <line x1="3" x2="5" y1="19" y2="21" /></g>"#,
    ),
};

pub static TRASH_2: Icon = Icon {
    name: "trash-2",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M3 6h18" /> <path d="M19 6v14c0 1-1 2-2 2H7c-1"#,
        r#" 0-2-1-2-2V6" /> <path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2" /> <line x1="10""#,
        r#" x2="10" y1="11" y2="17" /> <line x1="14" x2="14" y1="11" y2="17" /></g>"#,
    ),
};

pub static TRIANGLE_ALERT: Icon = Icon {
    name: "triangle-alert",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4"#,
        r#" 21h16a2 2 0 0 0 1.73-3" /> <path d="M12 9v4" /> <path d="M12 17h.01" /></g>"#,
    ),
};

pub static UNDO_2: Icon = Icon {
    name: "undo-2",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M9 14 4 9l5-5" /> <path d="M4 9h10.5a5.5 5.5 0 0 1"#,
        r#" 5.5 5.5a5.5 5.5 0 0 1-5.5 5.5H11" /></g>"#,
    ),
};

pub static WAYPOINTS: Icon = Icon {
    name: "waypoints",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><circle cx="12" cy="4.5" r="2.5" /> <path d="m10.2 6.3-3.9"#,
        r#" 3.9" /> <circle cx="4.5" cy="12" r="2.5" /> <path d="M7 12h10" /> <circle cx="19.5""#,
        r#" cy="12" r="2.5" /> <path d="m13.8 17.7 3.9-3.9" /> <circle cx="12" cy="19.5""#,
        r#" r="2.5" /></g>"#,
    ),
};

pub static X: Icon = Icon {
    name: "x",
    view: 24.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round""#,
        r#" stroke-linejoin="round"><path d="M18 6 6 18" /> <path d="m6 6 12 12" /></g>"#,
    ),
};

/// Finds an icon by its kebab-case file stem, such as `"triangle-alert"`.
pub fn by_file(name: &str) -> Option<&'static Icon> {
    assert!(!name.is_empty(), "icon name must not be empty");
    ALL.iter().copied().find(|icon| icon.name == name)
}

/// Maps the original frontend's component names onto Lucide 0.468 file names.
///
/// Lucide renamed `AlertTriangle`, `CheckCircle2` and `Loader2` to `TriangleAlert`,
/// `CircleCheck` and `LoaderCircle`; the alias table bridges the old names.
pub fn by_legacy_name(name: &str) -> Option<&'static Icon> {
    assert!(!name.is_empty(), "icon name must not be empty");
    let mut kebab = String::with_capacity(name.len() + 4);
    for (index, ch) in name.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if index > 0 {
                kebab.push('-');
            }
            kebab.push(ch.to_ascii_lowercase());
        } else if ch.is_ascii_digit() {
            if index > 0 {
                kebab.push('-');
            }
            kebab.push(ch);
        } else {
            kebab.push(ch);
        }
    }
    by_file(alias(&kebab))
}

fn alias(name: &str) -> &str {
    match name {
        "alert-triangle" => "triangle-alert",
        "check-circle-2" => "circle-check",
        "loader-2" => "loader-circle",
        other => other,
    }
}

/// Draws `def` at `size` points in `color`.
pub fn glyph(def: &'static Icon, size: f32, color: Color) -> El {
    assert!(size > 0.0, "icon size must be positive");
    icon(def, size).color(color)
}
