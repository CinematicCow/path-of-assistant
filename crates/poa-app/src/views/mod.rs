//! Root shell: sidebar, workspace, status bar and the modal layer.

pub mod build_stage;
pub mod chat;
pub mod composer;
pub mod header;
pub mod sidebar;
pub mod widgets;

use rune::{Cx, El, Tx, col, el, row, text};

use crate::state::{AppState, ConnectionStatus, Modal};
use crate::theme::{self, Theme};

pub fn root(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let t = crate::theme::theme();
    let mut shell = row().key("root").w_full().h_full().fill(t.page);
    if s.sidebar_open {
        shell = shell
            .child(sidebar::sidebar(s, t))
            .child(el().key("sidebar-divider").w(1.0).h_full().fill(t.border));
    }
    shell = shell.child(workspace(s, t));
    let mut root = el().key("app").w_full().h_full().fill(t.page).child(shell);
    if let Some(modal) = s.modals.open {
        root = root.child(modal_layer(modal, t));
    }
    root
}

fn workspace(s: &AppState, t: &Theme) -> El {
    let mut body = row().key("workspace-body").w_full().grow(1.0).min_h(0.0);
    if s.build_stage_open {
        body = body
            .child(build_stage::stage(s, t))
            .child(build_stage::resize_handle(t));
    }
    body = body.child(chat::chat_pane(s, t));
    col()
        .key("workspace")
        .grow(1.0)
        .shrink()
        .h_full()
        .min_h(0.0)
        .fill(t.page)
        .child(header::header(s, t))
        .child(build_stage::tab_strip(s, t))
        .child(build_stage::stats_strip(s, t))
        .child(body)
        .child(status_bar(s, t))
}

fn status_bar(s: &AppState, t: &Theme) -> El {
    let (message, ink) = if let Some(error) = &s.status.error {
        (error.clone(), t.danger)
    } else if let Some(notice) = &s.status.notice {
        (notice.clone(), t.gold)
    } else {
        (String::new(), t.text_muted)
    };
    let dot = match s.status.connection {
        ConnectionStatus::Offline => t.text_muted,
        ConnectionStatus::Connecting => t.warning,
        ConnectionStatus::Online => t.success,
    };
    row()
        .key("status-bar")
        .w_full()
        .h(22.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .fill(t.panel_deep)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
        .child(el().size(6.0, 6.0).radius(3.0).fill(dot))
        .child(
            text(s.status.connection.label())
                .font(theme::body(9.5, 500.0))
                .color(t.text_muted),
        )
        .child(
            text(message)
                .font(theme::body(9.5, 400.0))
                .color(ink)
                .truncate(),
        )
        .child(el().grow(1.0))
        .child(
            text(format!("Overlay: {}", s.overlay.mode.label()))
                .font(theme::mono(9.5, 400.0))
                .color(t.text_muted),
        )
}

fn modal_layer(modal: Modal, t: &Theme) -> El {
    assert!(!modal.key().is_empty(), "a modal is addressable");
    assert!(!modal.title().is_empty(), "a modal is titled");
    debug_assert!(!modal.trigger_key().is_empty(), "a modal returns focus");
    el().key("modal-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .fill(t.shadow)
        .child(
            col()
                .key(modal.key())
                .role("dialog")
                .labelled_by("modal-title")
                .w(460.0)
                .padding(16.0)
                .gap(10.0)
                .radius(6.0)
                .fill(t.panel)
                .border(1.0, t.border_strong)
                .shadow(12.0, 28.0, t.shadow)
                .modal_tx(true, |s: &mut AppState, _tx: &mut Tx| s.modals.close())
                .on_escape(|s: &mut AppState, _tx: &mut Tx| s.modals.close())
                .focus_return(modal.trigger_key())
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(
                            text(modal.title())
                                .key("modal-title")
                                .font(theme::display(15.0, 600.0))
                                .color(t.gold),
                        )
                        .child(el().grow(1.0))
                        .child(
                            widgets::icon_button("modal-close", &crate::icons::X, "Close", t)
                                .autofocus()
                                .on_press(|s: &mut AppState, _tx: &mut Tx| s.modals.close()),
                        ),
                )
                .child(modal_body(modal, t)),
        )
}

fn modal_body(modal: Modal, t: &Theme) -> El {
    match modal {
        Modal::BuildMemory => build_memory_body(t),
        Modal::ItemPaste => item_paste_body(t),
        Modal::Settings => settings_body(t),
        Modal::OverlaySettings => overlay_settings_body(t),
    }
}

fn build_memory_body(t: &Theme) -> El {
    col()
        .w_full()
        .gap(6.0)
        .child(
            text("Notes the assistant keeps for this build.")
                .font(theme::body(11.0, 400.0))
                .color(t.text_muted)
                .wrap(),
        )
        .child(
            col()
                .key("memory-notes")
                .w_full()
                .padding(8.0)
                .gap(4.0)
                .radius(4.0)
                .fill(t.panel_deep)
                .border(1.0, t.border)
                .child(
                    text("Mana stacker: keep clarity and arcane surge.")
                        .font(theme::body(11.0, 400.0))
                        .color(t.text)
                        .wrap(),
                )
                .child(
                    text("Fire resistance is capped by the two-stone ring.")
                        .font(theme::body(11.0, 400.0))
                        .color(t.text)
                        .wrap(),
                ),
        )
}

fn item_paste_body(t: &Theme) -> El {
    col()
        .w_full()
        .gap(6.0)
        .child(
            text("Paste an item copied in game with Ctrl+C.")
                .font(theme::body(11.0, 400.0))
                .color(t.text_muted)
                .wrap(),
        )
        .child(
            col()
                .key("item-paste-preview")
                .w_full()
                .padding(8.0)
                .radius(4.0)
                .fill(t.panel_deep)
                .border(1.0, t.border)
                .child(
                    text("Rarity: Rare\nSapphire Ring\n+25% to Fire Resistance")
                        .font(theme::mono(10.5, 400.0))
                        .color(t.gold_bright)
                        .wrap(),
                ),
        )
}

fn settings_body(t: &Theme) -> El {
    col()
        .w_full()
        .gap(6.0)
        .child(setting_row(
            "setting-price-check",
            "Price check",
            "Opt-in".to_owned(),
            t,
        ))
        .child(setting_row(
            "setting-game-log",
            "Game log",
            "Disabled".to_owned(),
            t,
        ))
        .child(setting_row(
            "setting-overlay",
            "Overlay hotkey",
            "\"".to_owned(),
            t,
        ))
        .child(
            widgets::text_button("open-overlay-settings", "Overlay settings", t).on_press(
                |s: &mut AppState, _tx: &mut Tx| s.modals.open = Some(Modal::OverlaySettings),
            ),
        )
}

fn overlay_settings_body(t: &Theme) -> El {
    col()
        .w_full()
        .gap(6.0)
        .child(setting_row(
            "setting-click-through",
            "Click through",
            "On".to_owned(),
            t,
        ))
        .child(setting_row(
            "setting-opacity",
            "Opacity",
            "85%".to_owned(),
            t,
        ))
        .child(setting_row("setting-hotkey", "Hotkey", "\"".to_owned(), t))
}

fn setting_row(key: &'static str, label: &'static str, value: String, t: &Theme) -> El {
    assert!(!key.is_empty(), "a setting is addressable");
    assert!(!label.is_empty(), "a setting needs a label");
    debug_assert!(value.chars().count() <= 32, "a setting value stays short");
    row()
        .key(key)
        .w_full()
        .justify_between()
        .gap(8.0)
        .center_y()
        .child(text(label).font(theme::body(11.0, 500.0)).color(t.text))
        .child(
            text(value)
                .font(theme::mono(11.0, 400.0))
                .color(t.gold_bright),
        )
}
