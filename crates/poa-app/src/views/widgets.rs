//! Small shared element builders: buttons, badges and empty states.

use rune::{Color, Cursor, El, Icon, el, text};

use crate::icons;
use crate::theme::{self, Theme};

/// A focusable text button with a gold focus ring.
pub fn text_button(key: &'static str, label: &'static str, t: &Theme) -> El {
    assert!(!label.is_empty(), "a button needs a label");
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(28.0)
        .px(10.0)
        .center()
        .radius(4.0)
        .fill(t.panel_alt)
        .border(1.0, t.border_strong)
        .hover_fill(t.panel)
        .press_fill(t.selection)
        .focus_border(t.focus)
        .child(text(label).font(theme::body(11.0, 500.0)).color(t.text))
}

/// A focusable pill button with an icon and a label, used by the chat toolbar.
pub fn tool_button(
    key: &'static str,
    label: &str,
    def: &'static Icon,
    t: &Theme,
    disabled: bool,
) -> El {
    assert!(!label.is_empty(), "a tool needs a label");
    let ink = if disabled { t.text_muted } else { t.text };
    let mut button = el()
        .key(key)
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .focusable(!disabled)
        .press_on_return()
        .cursor(if disabled {
            Cursor::Default
        } else {
            Cursor::Pointer
        })
        .h(24.0)
        .px(9.0)
        .gap(6.0)
        .center_y()
        .radius(12.0)
        .fill(t.panel_alt)
        .border(1.0, t.border_strong)
        .hover_fill(t.panel)
        .press_fill(t.selection)
        .focus_border(t.focus)
        .child(icons::glyph(
            def,
            13.0,
            if disabled { t.text_muted } else { t.gold },
        ))
        .child(
            text(label.to_owned())
                .font(theme::body(11.0, 500.0))
                .color(ink),
        );
    if disabled {
        button = button.disabled(true).fill(t.panel_deep);
    }
    button
}

/// An icon-only button; the label is its accessible name and tooltip.
pub fn icon_button(key: &'static str, def: &'static Icon, label: &'static str, t: &Theme) -> El {
    assert!(!label.is_empty(), "an icon button needs a label");
    el().key(key)
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(26.0, 26.0)
        .center()
        .radius(4.0)
        .fill(t.panel_alt)
        .border(1.0, t.border_strong)
        .hover_fill(t.panel)
        .press_fill(t.selection)
        .focus_border(t.focus)
        .child(icons::glyph(def, 14.0, t.text))
}

/// A small status pill, such as a resistance badge.
pub fn badge(key: impl rune::IntoMemoKey, label: &str, ink: Color, t: &Theme) -> El {
    assert!(!label.is_empty(), "a badge needs a label");
    el().key(key)
        .h(20.0)
        .px(7.0)
        .center()
        .radius(10.0)
        .fill(t.panel)
        .border(1.0, t.border_strong)
        .child(
            text(label.to_owned())
                .font(theme::mono(10.0, 500.0))
                .color(ink),
        )
}

/// A centered empty state with an icon, title and hint.
pub fn empty_state(
    key: &'static str,
    def: &'static Icon,
    title: &'static str,
    hint: &'static str,
    t: &Theme,
) -> El {
    el().key(key)
        .w_full()
        .h_full()
        .center()
        .padding(20.0)
        .child(
            el().center()
                .gap(10.0)
                .child(icons::glyph(def, 26.0, t.gold))
                .child(
                    text(title)
                        .font(theme::display(17.0, 600.0))
                        .color(t.text_bright),
                )
                .child(
                    text(hint)
                        .font(theme::body(12.0, 400.0))
                        .color(t.text_muted)
                        .max_w(360.0)
                        .wrap(),
                ),
        )
}
