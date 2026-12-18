//! Left environments sidebar: groups, sessions and the new-chat action.

use rune::{Color, Cursor, El, ScrollSpec, col, el, row, text};

use crate::icons;
use crate::state::{AppState, EnvGroup, MAX_ENV_GROUPS, MAX_SESSIONS_PER_GROUP, SessionSummary};
use crate::theme::{self, SIDEBAR_W, Theme};
use crate::views::widgets;

pub fn sidebar(s: &AppState, t: &Theme) -> El {
    debug_assert!(s.sessions.groups.len() <= MAX_ENV_GROUPS);
    col()
        .key("sidebar")
        .role("region")
        .label("Environments and sessions")
        .w(SIDEBAR_W)
        .h_full()
        .min_h(0.0)
        .fill(t.sidebar)
        .child(header(s, t))
        .child(body(s, t))
}

fn header(_s: &AppState, t: &Theme) -> El {
    let new_chat = el()
        .key("new-chat")
        .role("button")
        .label("New chat")
        .help("Start a new chat in General")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(22.0)
        .px(7.0)
        .gap(4.0)
        .center_y()
        .radius(3.0)
        .fill(t.panel_alt)
        .border(1.0, t.border_accent)
        .hover_fill(t.panel)
        .press_fill(t.selection)
        .focus_border(t.focus)
        .on_press(|s: &mut AppState| s.new_chat())
        .child(icons::glyph(&icons::PLUS, 11.0, t.gold))
        .child(
            text("New chat")
                .font(theme::body(10.0, 500.0))
                .color(t.text_bright),
        );
    row()
        .key("sidebar-header")
        .w_full()
        .h(42.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .fill(t.sidebar)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(icons::glyph(&icons::FOLDER_KANBAN, 13.0, t.gold))
        .child(
            text("Environments")
                .font(theme::display(12.0, 600.0))
                .color(t.gold),
        )
        .child(el().grow(1.0))
        .child(
            widgets::icon_button(
                "refresh-sessions",
                &icons::REFRESH_CW,
                "Refresh sessions",
                t,
            )
            .on_press(|s: &mut AppState| s.refresh_sessions()),
        )
        .child(new_chat)
}

fn body(s: &AppState, t: &Theme) -> El {
    debug_assert!(s.sessions.groups.len() <= MAX_ENV_GROUPS);
    let mut list = col().key("env-list").w_full().gap(6.0).padding(8.0);
    if s.sessions.groups.is_empty() {
        list = list.child(
            text("No sessions yet. Import a PoB2 or Mobalytics build above, or start chatting.")
                .font(theme::body(11.0, 400.0))
                .color(t.text_muted)
                .wrap()
                .px(4.0)
                .py(12.0),
        );
    }
    let mut rendered = 0usize;
    for (index, group) in s.sessions.groups.iter().enumerate() {
        debug_assert!(group.sessions.len() <= MAX_SESSIONS_PER_GROUP);
        rendered += 1;
        list = list.child(env_group(index, group, s, t));
    }
    debug_assert_eq!(rendered, s.sessions.groups.len(), "every group renders");
    col()
        .key("sidebar-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(list)
}

fn env_group(index: usize, group: &EnvGroup, s: &AppState, t: &Theme) -> El {
    assert!(index < MAX_ENV_GROUPS, "an environment index is in range");
    assert!(!group.key.is_empty(), "an environment has a key");
    debug_assert!(group.sessions.len() <= MAX_SESSIONS_PER_GROUP);
    let is_active = group
        .sessions
        .iter()
        .any(|session| Some(session.id) == s.sessions.active_session);
    debug_assert!(
        !is_active || s.sessions.active_session.is_some(),
        "an active group owns the selected session"
    );
    let mut card = col()
        .key(format!("env-{}", group.key))
        .w_full()
        .radius(4.0)
        .fill(if is_active { t.panel } else { t.panel_deep })
        .border(1.0, if is_active { t.border_accent } else { t.border })
        .child(env_header(index, group, t));
    if !group.collapsed {
        let mut rows = col()
            .key(format!("env-sessions-{}", group.key))
            .w_full()
            .gap(1.0)
            .padding(3.0);
        for session in &group.sessions {
            rows = rows.child(session_row(session, s, t));
        }
        card = card.child(rows);
    }
    card
}

fn env_header(index: usize, group: &EnvGroup, t: &Theme) -> El {
    assert!(index < MAX_ENV_GROUPS, "an environment header has an index");
    assert!(!group.key.is_empty(), "an environment header has a key");
    assert!(!group.title.is_empty(), "an environment header has a title");
    debug_assert!(group.sessions.len() <= MAX_SESSIONS_PER_GROUP);
    let chevron = if group.collapsed {
        &icons::CHEVRON_RIGHT
    } else {
        &icons::CHEVRON_DOWN
    };
    let marker = if group.is_build_env {
        &icons::SWORDS
    } else {
        &icons::SPARKLES
    };
    let marker_color = if group.is_build_env {
        t.danger
    } else {
        t.warning
    };
    row()
        .key(format!("env-header-{}", group.key))
        .w_full()
        .px(6.0)
        .py(4.0)
        .gap(4.0)
        .center_y()
        .child(
            row()
                .key(format!("env-toggle-{}", group.key))
                .role("button")
                .label(format!("Toggle {}", group.title))
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .grow(1.0)
                .shrink()
                .gap(5.0)
                .center_y()
                .radius(3.0)
                .focus_fill(t.selection)
                .on_press(move |s: &mut AppState| s.toggle_env(index))
                .child(icons::glyph(chevron, 12.0, t.text_muted))
                .child(icons::glyph(marker, 12.0, marker_color))
                .child(
                    text(group.title.clone())
                        .font(theme::body(11.0, 600.0))
                        .color(t.text_bright)
                        .shrink()
                        .truncate(),
                ),
        )
        .child(
            el().key(format!("env-new-{}", group.key))
                .role("button")
                .label(format!("New chat in {}", group.title))
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .size(18.0, 18.0)
                .center()
                .radius(3.0)
                .hover_fill(t.panel_alt)
                .press_fill(t.selection)
                .focus_border(t.focus)
                .on_press(|s: &mut AppState| s.new_chat())
                .child(icons::glyph(&icons::PLUS, 11.0, t.text_muted)),
        )
}

fn session_row(session: &SessionSummary, s: &AppState, t: &Theme) -> El {
    let id = session.id;
    assert!(id > 0, "a session row has a session id");
    debug_assert!(
        s.sessions.find(id).is_some(),
        "a rendered session is listed"
    );
    let active = s.sessions.active_session == Some(id);
    debug_assert!(
        !active || s.sessions.active_title() == session.title,
        "the active row matches the active title"
    );
    row()
        .key(format!("session-{id}"))
        .role("option")
        .label(session.title.clone())
        .focusable(true)
        .focus_selected(active)
        .focus_fill(t.selection)
        .cursor(Cursor::Pointer)
        .w_full()
        .px(6.0)
        .py(5.0)
        .gap(6.0)
        .radius(3.0)
        .fill(if active { t.active } else { Color::TRANSPARENT })
        .hover_fill(t.panel_alt)
        .press_fill(t.selection)
        .on_press(move |s: &mut AppState| s.select_session(id))
        .child(icons::glyph(&icons::MESSAGE_SQUARE, 12.0, t.warning))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .gap(1.0)
                .child(
                    text(session.title.clone())
                        .font(theme::body(11.0, 500.0))
                        .color(if active { t.text_bright } else { t.text })
                        .truncate(),
                )
                .child(
                    text(session.memory.clone())
                        .font(theme::body(10.0, 400.0))
                        .color(t.text_muted)
                        .truncate(),
                ),
        )
        .child(
            el().key(format!("delete-session-{id}"))
                .role("button")
                .label(format!("Delete {}", session.title))
                .help("Delete session")
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .size(18.0, 18.0)
                .center()
                .radius(3.0)
                .hover_fill(t.selection)
                .focus_border(t.focus)
                .on_press(move |s: &mut AppState| s.delete_session(id))
                .child(icons::glyph(&icons::TRASH_2, 11.0, t.text_muted)),
        )
}
