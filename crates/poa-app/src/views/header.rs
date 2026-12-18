//! Top workspace bar: sidebar toggle, brand, import form and panel actions.

use rune::{Cursor, El, Tx, col, el, row, text};

use crate::icons;
use crate::state::{AppState, MAX_TITLE_CHARS, clamp_text};
use crate::theme::{self, Theme};
use crate::views::widgets;

const IMPORT_PLACEHOLDER: &str = "Paste Mobalytics URL, pobb.in link, or PoB2 share code...";

pub fn header(s: &AppState, t: &Theme) -> El {
    let memory = memory_label(s);
    debug_assert!(!memory.is_empty(), "the memory button always has a label");
    row()
        .key("workspace-header")
        .w_full()
        .h(46.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .fill(t.panel_deep)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(
            widgets::icon_button("sidebar-toggle", &icons::PANEL_LEFT, "Toggle sidebar", t)
                .on_press(|s: &mut AppState| s.toggle_sidebar()),
        )
        .child(brand(t))
        .child(import_form(s, t))
        .child(
            widgets::tool_button("refresh-pob", "Refresh PoB2", &icons::REFRESH_CW, t, false)
                .on_press(|s: &mut AppState| s.refresh_pob()),
        )
        .child(
            widgets::tool_button("overlay-button", "Overlay", &icons::LAYERS, t, false)
                .on_press(|s: &mut AppState| s.cycle_overlay()),
        )
        .child(
            widgets::tool_button("memory-button", &memory, &icons::BOOKMARK_CHECK, t, false)
                .on_press(|s: &mut AppState| s.toggle_modal(crate::state::Modal::BuildMemory)),
        )
        .child(
            widgets::icon_button("settings-button", &icons::SETTINGS, "Settings", t)
                .on_press(|s: &mut AppState| s.toggle_modal(crate::state::Modal::Settings)),
        )
        .child(
            widgets::tool_button("hide-button", "Hide", &icons::MINIMIZE_2, t, false)
                .on_press(|s: &mut AppState| s.toggle_build_stage()),
        )
}

/// The memory button shows the active session summary, as the original UI does.
fn memory_label(s: &AppState) -> String {
    let summary = memory_summary(s);
    if summary.is_empty() {
        return "Memory".to_owned();
    }
    let label = format!("Memory: {}", clamp_text(&summary, 24));
    debug_assert!(label.chars().count() <= 32);
    label
}

fn memory_summary(s: &AppState) -> String {
    if let Some(session) = s.sessions.active_session.and_then(|id| s.sessions.find(id)) {
        debug_assert!(session.memory.chars().count() <= MAX_TITLE_CHARS);
        if !session.memory.is_empty() {
            return session.memory.clone();
        }
    }
    let notes = s.build.memory.notes.len();
    if notes == 0 {
        return String::new();
    }
    format!("{notes} note{}", if notes == 1 { "" } else { "s" })
}

fn brand(t: &Theme) -> El {
    row()
        .key("brand")
        .gap(6.0)
        .center_y()
        .shrink()
        .child(
            el().size(24.0, 24.0)
                .center()
                .radius(2.0)
                .fill(t.panel_alt)
                .border(1.0, t.crimson_soft)
                .child(text("II").font(theme::display(11.0, 700.0)).color(t.gold)),
        )
        .child(
            text("PoE 2 Assistant")
                .font(theme::display(13.0, 600.0))
                .color(t.text_bright)
                .truncate(),
        )
}

fn import_form(s: &AppState, t: &Theme) -> El {
    let disabled = import_disabled(s);
    debug_assert_eq!(
        disabled,
        s.import.loading || s.import.url.text.trim().is_empty(),
        "import is disabled only while loading or empty"
    );
    col()
        .key("import-form")
        .grow(1.0)
        .shrink()
        .min_w(140.0)
        .gap(2.0)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(import_input(s, t))
                .child(import_button(t, disabled)),
        )
        .child(import_error(s, t))
}

fn import_disabled(s: &AppState) -> bool {
    s.import.loading || s.import.url.text.trim().is_empty()
}

fn import_input(s: &AppState, t: &Theme) -> El {
    debug_assert!(!IMPORT_PLACEHOLDER.is_empty());
    rune::text_input(&s.import.url, theme::body(11.5, 400.0))
        .key("import-input")
        .label("Build import")
        .placeholder(IMPORT_PLACEHOLDER, t.text_muted)
        .color(t.text)
        .grow(1.0)
        .shrink()
        .h(28.0)
        .px(8.0)
        .radius(3.0)
        .fill(t.chat)
        .border(1.0, t.border_strong)
        .focus_border(t.crimson)
        .on_edit(|s: &mut AppState| &mut s.import.url)
        .on_submit(|s: &mut AppState, _tx: &mut Tx| s.submit_import())
}

fn import_button(t: &Theme, disabled: bool) -> El {
    let mut import_button = el()
        .key("import-button")
        .role("button")
        .label("Import build")
        .help("Import a PoB2 or Mobalytics build")
        .focusable(!disabled)
        .press_on_return()
        .cursor(if disabled {
            Cursor::Default
        } else {
            Cursor::Pointer
        })
        .h(28.0)
        .px(10.0)
        .center()
        .radius(3.0)
        .border(1.0, t.crimson_soft)
        .focus_border(t.focus)
        .child(
            text("Import")
                .font(theme::body(11.0, 600.0))
                .color(rune::Color::WHITE),
        );
    if disabled {
        import_button = import_button
            .disabled(true)
            .fill(t.panel)
            .border(1.0, t.border);
    } else {
        import_button = import_button
            .fill(t.crimson_deep)
            .hover_fill(t.crimson)
            .press_fill(t.selection)
            .on_press(|s: &mut AppState| s.submit_import());
    }
    import_button
}

fn import_error(s: &AppState, t: &Theme) -> El {
    if let Some(error) = &s.import.error {
        debug_assert!(!error.is_empty(), "an import error carries text");
        text(error.clone())
            .font(theme::body(10.0, 400.0))
            .color(t.danger)
            .truncate()
    } else {
        el().h(0.0)
    }
}
