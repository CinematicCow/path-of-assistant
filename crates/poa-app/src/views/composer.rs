//! Composer: multi-line input, paste and attach actions, send or stop.

use rune::{Cursor, El, Tx, col, el, row, text, text_input};

use crate::icons;
use crate::state::{AppState, MAX_ATTACHMENTS, MAX_IMAGES, Modal};
use crate::theme::{self, Theme};
use crate::views::chat;
use crate::views::widgets;

/// Placeholder text follows the original composer: attachments first, then layout.
fn placeholder(s: &AppState) -> &'static str {
    let text = if !s.chat.images.is_empty() {
        "Ask about the attached screenshot(s), or press Enter to analyze..."
    } else if !s.chat.attachments.is_empty() {
        "Ask about the attached item(s), or press Enter to analyze..."
    } else if s.build_stage_open {
        "Ask a question, drag an item/screenshot, or Ctrl+V..."
    } else {
        "Ask about PoE 2 builds, mechanics, passives, or Ctrl+V an item/screenshot..."
    };
    debug_assert!(!text.is_empty(), "the composer always has a placeholder");
    text
}

pub fn composer(s: &AppState, t: &Theme) -> El {
    let streaming = s.chat.streaming().is_some();
    debug_assert!(s.chat.attachments.len() <= MAX_ATTACHMENTS);
    debug_assert!(s.chat.images.len() <= MAX_IMAGES);
    let mut box_el = col()
        .key("composer")
        .w_full()
        .padding(6.0)
        .gap(6.0)
        .radius(6.0)
        .fill(t.chat)
        .border(1.0, t.border_strong)
        .child(chips(s, t))
        .child(
            text_input(&s.chat.composer, theme::body(12.5, 400.0))
                .key("composer-input")
                .label("Message")
                .placeholder(placeholder(s), t.text_muted)
                .color(t.text)
                .w_full()
                .min_h(52.0)
                .max_h(120.0)
                .px(4.0)
                .fill(t.chat)
                .focus_border(t.focus)
                .on_edit(|s: &mut AppState| &mut s.chat.composer)
                .on_submit(|s: &mut AppState, tx: &mut Tx| {
                    s.send_message(tx);
                }),
        )
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    widgets::icon_button("paste-button", &icons::CLIPBOARD_PASTE, "Paste item", t)
                        .on_press(|s: &mut AppState| s.toggle_modal(Modal::ItemPaste)),
                )
                .child(
                    widgets::icon_button("attach-image", &icons::IMAGE_PLUS, "Attach image", t)
                        .on_press(|s: &mut AppState| chat::attach_demo_image(s)),
                )
                .child(el().grow(1.0))
                .child(
                    text("Enter sends")
                        .font(theme::body(9.5, 400.0))
                        .color(t.text_muted),
                )
                .child(action(s, t, streaming)),
        );
    if let Some(error) = &s.status.error {
        box_el = box_el.child(
            text(error.clone())
                .font(theme::body(10.0, 400.0))
                .color(t.danger)
                .truncate(),
        );
    }
    col()
        .key("composer-shell")
        .w_full()
        .padding(10.0)
        .gap(4.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
        .child(box_el)
}

fn chips(s: &AppState, t: &Theme) -> El {
    debug_assert!(s.chat.attachments.len() <= MAX_ATTACHMENTS);
    debug_assert!(s.chat.images.len() <= MAX_IMAGES);
    let mut row_el = row().gap(4.0).flex_wrap();
    for (index, attachment) in s.chat.attachments.iter().enumerate() {
        assert!(index < MAX_ATTACHMENTS, "an attachment chip has an index");
        assert!(!attachment.name.is_empty(), "an attachment chip has a name");
        row_el = row_el.child(widgets::badge(
            format!("attachment-{index}"),
            &attachment.name,
            t.gold,
            t,
        ));
    }
    for (index, _) in s.chat.images.iter().enumerate() {
        assert!(index < MAX_IMAGES, "an image chip has an index");
        row_el = row_el.child(widgets::badge(
            format!("image-{index}"),
            "image",
            t.text_muted,
            t,
        ));
    }
    row_el
}

fn action(s: &AppState, t: &Theme, streaming: bool) -> El {
    debug_assert_eq!(
        streaming,
        s.chat.streaming().is_some(),
        "the action matches the streaming state"
    );
    if streaming {
        return el()
            .key("stop-button")
            .role("button")
            .label("Stop reply")
            .help("Stop the streaming reply")
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .size(30.0, 30.0)
            .center()
            .radius(4.0)
            .fill(t.panel_alt)
            .border(1.0, t.danger)
            .hover_fill(t.panel)
            .press_fill(t.selection)
            .focus_border(t.focus)
            .on_press(|s: &mut AppState| s.stop_reply())
            .child(icons::glyph(&icons::SQUARE, 12.0, t.danger));
    }
    let empty = s.chat.composer.text.trim().is_empty();
    debug_assert!(
        s.chat.streaming().is_none(),
        "the send action shows only while idle"
    );
    let mut send = el()
        .key("send-button")
        .role("button")
        .label("Send message")
        .help("Send message")
        .focusable(!empty)
        .press_on_return()
        .cursor(if empty {
            Cursor::Default
        } else {
            Cursor::Pointer
        })
        .size(30.0, 30.0)
        .center()
        .radius(4.0)
        .border(1.0, t.crimson_soft)
        .focus_border(t.focus)
        .child(icons::glyph(
            &icons::SEND,
            13.0,
            if empty { t.text_muted } else { t.text_bright },
        ));
    if empty {
        send = send.disabled(true).fill(t.panel);
    } else {
        send = send
            .fill(t.crimson_deep)
            .hover_fill(t.crimson)
            .press_fill(t.selection)
            .on_press(|s: &mut AppState, tx: &mut Tx| {
                s.send_message(tx);
            });
    }
    send
}
