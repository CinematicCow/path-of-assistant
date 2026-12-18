//! Chat pane: header, item toolbar, streamed messages, comparison cards and the hero state.

use rune::{Color, El, ScrollSpec, Tx, col, el, row, text};

use crate::icons;
use crate::state::{
    AppState, ChatMessage, ComparisonSummary, ComparisonVerdict, ConnectionStatus, MAX_ATTACHMENTS,
    MAX_IMAGES, MAX_LOCAL_CHANGES, MAX_MESSAGES, MAX_SUPPORTS, MessageRole, Modal, WorkspaceTab,
    push_bounded,
};
use crate::theme::{self, CHAT_W, Theme};
use crate::views::composer;
use crate::views::widgets;

const PRICE_CHECK_PREFILL: &str = "How much is this worth right now? ";
const TRADE_SEARCH_PREFILL: &str = "Find me a trade search link for: ";
const PASSIVE_PATH_PREFILL: &str = "What is the shortest passive tree path to: ";
const TREE_QUESTION: &str =
    "How many passive points does it take from Ranger start to reach Arcane Archery?";
const UPGRADE_QUESTION: &str = "What is my highest-impact gear upgrade right now?";
const RESIST_QUESTION: &str = "How should I cap my missing resistances without losing DPS?";
const SUPPORT_QUESTION: &str = "Which support gem swap gives the biggest damage boost?";

pub fn chat_pane(s: &AppState, t: &Theme) -> El {
    debug_assert!(s.chat.messages.len() <= MAX_MESSAGES);
    debug_assert!(s.chat.attachments.len() <= MAX_ATTACHMENTS);
    debug_assert!(s.chat.images.len() <= MAX_IMAGES);
    let mut pane = col()
        .key("chat-pane")
        .h_full()
        .min_h(0.0)
        .fill(t.panel_deep)
        .border_sides([0.0, 0.0, 0.0, 1.0], t.border);
    pane = if s.build_stage_open {
        pane.w(CHAT_W)
    } else {
        pane.grow(1.0)
    };
    pane.child(chat_header(s, t))
        .child(toolbar(s, t))
        .child(messages_viewport(s, t))
        .child(composer::composer(s, t))
}

fn chat_header(s: &AppState, t: &Theme) -> El {
    let (dot, label) = match s.status.connection {
        ConnectionStatus::Offline => (t.text_muted, "Offline"),
        ConnectionStatus::Connecting => (t.warning, "Connecting"),
        ConnectionStatus::Online => (t.success, "Online"),
    };
    row()
        .key("chat-header")
        .w_full()
        .h(32.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(icons::glyph(&icons::MESSAGE_SQUARE, 12.0, t.gold))
        .child(
            text(s.sessions.active_title().to_owned())
                .font(theme::body(11.0, 600.0))
                .color(t.text_bright)
                .truncate(),
        )
        .child(el().grow(1.0))
        .child(el().size(6.0, 6.0).radius(3.0).fill(dot))
        .child(
            text(label)
                .font(theme::body(10.0, 400.0))
                .color(t.text_muted),
        )
}

fn toolbar(s: &AppState, t: &Theme) -> El {
    debug_assert!(s.build.local_changes.len() <= MAX_LOCAL_CHANGES);
    let mut tools = row()
        .key("chat-toolbar")
        .role("toolbar")
        .label("Chat tools")
        .w_full()
        .px(10.0)
        .py(6.0)
        .gap(5.0)
        .flex_wrap()
        .child(
            widgets::tool_button(
                "tool-compare",
                "Compare item",
                &icons::CLIPBOARD_PASTE,
                t,
                false,
            )
            .on_press(|s: &mut AppState| s.toggle_modal(Modal::ItemPaste)),
        )
        .child(
            widgets::tool_button("tool-price", "Price check", &icons::COINS, t, false)
                .on_press(|s: &mut AppState, tx: &mut Tx| prefill(s, tx, PRICE_CHECK_PREFILL)),
        )
        .child(
            widgets::tool_button("tool-trade", "Trade search", &icons::SEARCH, t, false)
                .on_press(|s: &mut AppState, tx: &mut Tx| prefill(s, tx, TRADE_SEARCH_PREFILL)),
        )
        .child(
            widgets::tool_button("tool-passive", "Passive path", &icons::WAYPOINTS, t, false)
                .on_press(|s: &mut AppState, tx: &mut Tx| prefill(s, tx, PASSIVE_PATH_PREFILL)),
        );
    let local_changes = s.build.local_changes.len();
    if local_changes > 0 {
        let label = format!("Undo equipped ({local_changes})");
        tools = tools.child(
            widgets::tool_button("tool-undo", &label, &icons::UNDO_2, t, s.build.undoing)
                .on_press(|s: &mut AppState| s.undo_equipped()),
        );
    }
    tools
}

fn prefill(s: &mut AppState, tx: &mut Tx, text: &'static str) {
    assert!(!text.is_empty(), "a prefill carries text");
    s.chat.composer.replace_text(text);
    debug_assert_eq!(s.chat.composer.text, text);
    tx.focus("composer-input", true);
}

fn messages_viewport(s: &AppState, t: &Theme) -> El {
    debug_assert!(s.chat.messages.len() <= MAX_MESSAGES);
    let mut list = col().key("chat-messages").w_full().gap(10.0).padding(10.0);
    if s.chat.messages.is_empty() {
        list = list.child(hero(s, t));
    }
    for message in &s.chat.messages {
        list = list.child(message_row(message, t));
    }
    col()
        .key("chat-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: true })
        .child(list)
}

fn hero(s: &AppState, t: &Theme) -> El {
    debug_assert!(
        s.chat.messages.is_empty(),
        "the hero shows only on an empty transcript"
    );
    col()
        .key("chat-hero")
        .w_full()
        .center()
        .padding(16.0)
        .gap(8.0)
        .child(hero_mark(t))
        .child(
            text("PoE 2 Assistant")
                .font(theme::display(20.0, 600.0))
                .color(t.text_bright),
        )
        .child(hero_subtitle(t))
        .child(hero_prompts(s, t))
}

fn hero_mark(t: &Theme) -> El {
    el().size(44.0, 44.0)
        .center()
        .radius(3.0)
        .fill(t.panel_alt)
        .border(1.0, t.gold)
        .child(text("II").font(theme::display(16.0, 700.0)).color(t.gold))
}

fn hero_subtitle(t: &Theme) -> El {
    text(
        "Ask in any language about builds, gear upgrades, skills, or passive routing - \
         or import a PoB2 / Mobalytics build above.",
    )
    .font(theme::body(12.0, 400.0))
    .color(t.text_muted)
    .max_w(360.0)
    .wrap()
}

fn hero_prompts(s: &AppState, t: &Theme) -> El {
    let mut prompts = row().gap(6.0).flex_wrap().justify_center();
    prompts = prompts
        .child(
            prompt_button(
                "prompt-paste".to_owned(),
                "Paste Ctrl+C item",
                &icons::CLIPBOARD_PASTE,
                t,
            )
            .on_press(|s: &mut AppState| s.toggle_modal(Modal::ItemPaste)),
        )
        .child(
            prompt_button(
                "prompt-tree".to_owned(),
                "Open Passive Tree",
                &icons::NETWORK,
                t,
            )
            .on_press(|s: &mut AppState| {
                s.build.tab = WorkspaceTab::PassiveTree;
                s.build_stage_open = true;
            }),
        )
        .child(
            prompt_button(
                "prompt-path".to_owned(),
                "Calculate Ranger path",
                &icons::SPARKLES,
                t,
            )
            .on_press(|s: &mut AppState, tx: &mut Tx| prefill(s, tx, TREE_QUESTION)),
        );
    if s.build.has_build() {
        for (index, question) in [UPGRADE_QUESTION, RESIST_QUESTION, SUPPORT_QUESTION]
            .iter()
            .enumerate()
        {
            let question: &'static str = question;
            prompts = prompts.child(
                prompt_button(
                    format!("prompt-build-{index}"),
                    question,
                    &icons::SPARKLES,
                    t,
                )
                .on_press(move |s: &mut AppState, tx: &mut Tx| prefill(s, tx, question)),
            );
        }
    }
    prompts
}

fn prompt_button(key: String, label: &str, def: &'static rune::Icon, t: &Theme) -> El {
    assert!(!key.is_empty(), "a prompt has a key");
    assert!(!label.is_empty(), "a prompt needs a label");
    el().key(key)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .h(28.0)
        .px(9.0)
        .gap(6.0)
        .center_y()
        .radius(4.0)
        .fill(t.panel_alt)
        .border(1.0, t.border_accent)
        .hover_fill(t.panel)
        .press_fill(t.selection)
        .focus_border(t.focus)
        .child(icons::glyph(def, 12.0, t.gold))
        .child(
            text(label.to_owned())
                .font(theme::body(10.5, 500.0))
                .color(t.text),
        )
}

fn message_row(message: &ChatMessage, t: &Theme) -> El {
    assert!(message.id > 0, "a message row has a message id");
    let row_el = row().key(format!("message-{}", message.id)).w_full();
    match message.role {
        MessageRole::User => row_el.justify_end().child(user_bubble(message, t)),
        MessageRole::Assistant => row_el.justify_start().child(assistant_block(message, t)),
    }
}

fn user_bubble(message: &ChatMessage, t: &Theme) -> El {
    assert_eq!(message.role, MessageRole::User);
    debug_assert!(!message.content.is_empty(), "a user bubble carries text");
    col()
        .max_w(320.0)
        .padding(9.0)
        .gap(4.0)
        .radius(6.0)
        .fill(t.panel_alt)
        .border(1.0, t.border_accent)
        .child(
            text(message.content.clone())
                .font(theme::body(12.0, 400.0))
                .color(t.text)
                .wrap(),
        )
}

fn assistant_block(message: &ChatMessage, t: &Theme) -> El {
    assert_eq!(message.role, MessageRole::Assistant);
    debug_assert!(
        message.error.is_none() || !message.streaming,
        "a failed reply is no longer streaming"
    );
    let mut block = col()
        .w_full()
        .shrink()
        .padding(9.0)
        .gap(6.0)
        .fill(t.chat)
        .border_sides([0.0, 0.0, 0.0, 2.0], t.crimson);
    for status in &message.statuses {
        block = block.child(
            row()
                .gap(5.0)
                .center_y()
                .child(icons::glyph(&icons::BOOK_OPEN, 11.0, t.warning))
                .child(
                    text(status.clone())
                        .font(theme::body(10.0, 400.0))
                        .color(t.text_muted)
                        .truncate(),
                ),
        );
    }
    if !message.content.is_empty() {
        block = block.child(
            text(message.content.clone())
                .font(theme::body(12.0, 400.0))
                .color(t.text)
                .wrap(),
        );
    }
    if message.streaming {
        block = block.child(
            row()
                .gap(6.0)
                .center_y()
                .child(icons::glyph(&icons::LOADER_CIRCLE, 12.0, t.danger))
                .child(
                    text("Streaming...")
                        .font(theme::body(10.5, 400.0))
                        .color(t.text_muted),
                ),
        );
    }
    for card in &message.comparisons {
        block = block.child(comparison_card(card, t));
    }
    if let Some(error) = &message.error {
        block = block.child(
            text(error.clone())
                .font(theme::mono(10.5, 400.0))
                .color(t.danger)
                .wrap(),
        );
    }
    block.child(
        text(format!("poa-agent / session {}", message.id))
            .font(theme::mono(9.5, 400.0))
            .color(t.text_muted),
    )
}

fn comparison_card(card: &ComparisonSummary, t: &Theme) -> El {
    assert!(!card.slot.is_empty(), "a comparison card needs a slot");
    assert!(
        !card.candidate.is_empty(),
        "a comparison card needs a candidate"
    );
    debug_assert!(card.resistance_impact.len() <= MAX_SUPPORTS);
    debug_assert!(card.warnings.len() <= MAX_SUPPORTS);
    col()
        .w_full()
        .padding(8.0)
        .gap(5.0)
        .radius(4.0)
        .fill(t.panel_deep)
        .border(1.0, t.border)
        .child(comparison_header(card, t))
        .child(
            text(card.candidate.clone())
                .font(theme::body(11.5, 600.0))
                .color(t.text_bright),
        )
        .child(comparison_equipped(card, t))
        .child(
            text(card.summary.clone())
                .font(theme::body(11.0, 400.0))
                .color(t.text)
                .wrap(),
        )
        .child(comparison_resistances(card, t))
        .child(comparison_warnings(card, t))
}

fn comparison_header(card: &ComparisonSummary, t: &Theme) -> El {
    row()
        .gap(6.0)
        .center_y()
        .child(widgets::badge(
            format!("verdict-{}", card.slot),
            card.verdict.label(),
            verdict_color(card.verdict, t),
            t,
        ))
        .child(
            text(card.slot.clone())
                .font(theme::body(10.0, 500.0))
                .color(t.text_muted),
        )
        .child(el().grow(1.0))
        .child(comparison_dps(card, t))
}

fn comparison_dps(card: &ComparisonSummary, t: &Theme) -> El {
    let mut dps_row = row().gap(6.0).center_y();
    if let Some(percent) = card.dps_percent {
        assert!(percent.is_finite(), "a dps delta is finite");
        let label = format!("{percent:+.1}% DPS");
        debug_assert!(!label.is_empty());
        dps_row = dps_row.child(
            text(label)
                .font(theme::mono(10.0, 600.0))
                .color(if percent >= 0.0 { t.success } else { t.danger }),
        );
    }
    dps_row
}

fn comparison_equipped(card: &ComparisonSummary, t: &Theme) -> El {
    match &card.equipped {
        Some(equipped) => {
            debug_assert!(!equipped.is_empty(), "an equipped name carries text");
            text(format!("vs {equipped}"))
                .font(theme::body(10.0, 400.0))
                .color(t.text_muted)
        }
        None => el(),
    }
}

fn comparison_resistances(card: &ComparisonSummary, t: &Theme) -> El {
    let mut resistances = row().gap(4.0).flex_wrap();
    for (name, delta) in &card.resistance_impact {
        assert!(!name.is_empty(), "a resistance badge has a name");
        resistances = resistances.child(widgets::badge(
            format!("{}-{name}", card.candidate),
            &format!("{name} {delta:+}%"),
            if *delta < 0 { t.danger } else { t.success },
            t,
        ));
    }
    resistances
}

fn comparison_warnings(card: &ComparisonSummary, t: &Theme) -> El {
    let mut warnings = col().gap(2.0);
    for warning in &card.warnings {
        assert!(!warning.is_empty(), "a warning carries text");
        warnings = warnings.child(
            row()
                .gap(4.0)
                .center_y()
                .child(icons::glyph(&icons::TRIANGLE_ALERT, 10.0, t.warning))
                .child(
                    text(warning.clone())
                        .font(theme::body(10.0, 400.0))
                        .color(t.warning)
                        .wrap(),
                ),
        );
    }
    warnings
}

/// Attaches a demo image chip; the native picker arrives in a later task.
pub fn attach_demo_image(s: &mut AppState) {
    if s.chat.attachments.len() >= MAX_ATTACHMENTS {
        s.status.error("Too many attachments");
        return;
    }
    push_bounded(
        &mut s.chat.attachments,
        crate::state::Attachment {
            name: "screenshot.png".to_owned(),
        },
        MAX_ATTACHMENTS,
    );
    if s.chat.images.len() < MAX_IMAGES {
        push_bounded(
            &mut s.chat.images,
            "image://screenshot".to_owned(),
            MAX_IMAGES,
        );
    }
    debug_assert!(!s.chat.attachments.is_empty());
    debug_assert!(s.chat.attachments.len() <= MAX_ATTACHMENTS);
    debug_assert!(s.chat.images.len() <= MAX_IMAGES);
    s.status.notice("Attached a demo image");
}

/// Unused colour helper kept for palette parity checks.
pub fn verdict_color(verdict: ComparisonVerdict, t: &Theme) -> Color {
    match verdict {
        ComparisonVerdict::Upgrade => t.success,
        ComparisonVerdict::Sidegrade => t.gold,
        ComparisonVerdict::Downgrade => t.danger,
        ComparisonVerdict::Inspect => t.text_muted,
    }
}
