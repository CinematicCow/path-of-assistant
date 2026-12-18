//! Build workspace: tab strip, PoB stats strip, stage content and the resize handle.

use rune::{Color, El, ScrollSpec, col, el, row, text};

use crate::icons;
use crate::state::{
    AppState, BuildItem, BuildVariant, MAX_ITEMS, MAX_LOCAL_CHANGES, MAX_PASSIVES, MAX_SKILLS,
    Rarity, WorkspaceTab,
};
use crate::theme::{self, RESIZE_W, Theme};
use crate::views::widgets;

const SLOTS: [&str; 6] = [
    "Weapon",
    "Helmet",
    "Body Armour",
    "Ring 1",
    "Ring 2",
    "Boots",
];

pub fn tab_strip(s: &AppState, t: &Theme) -> El {
    debug_assert!(s.build.local_changes.len() <= MAX_LOCAL_CHANGES);
    let mut tabs = row().gap(2.0).center_y();
    let mut rendered = 0usize;
    for tab in WorkspaceTab::ALL {
        rendered += 1;
        tabs = tabs.child(tab_button(s, tab, t));
    }
    debug_assert_eq!(rendered, WorkspaceTab::ALL.len(), "every tab renders");
    let mut strip = row()
        .key("workspace-tabs")
        .w_full()
        .h(36.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .fill(t.panel_deep)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(tabs)
        .child(el().grow(1.0));
    if !s.build.local_changes.is_empty() {
        let count = s.build.local_changes.len();
        strip = strip.child(widgets::badge(
            "local-changes",
            &format!("{count} local changes"),
            t.warning,
            t,
        ));
    }
    strip
}

fn tab_button(s: &AppState, tab: WorkspaceTab, t: &Theme) -> El {
    let active = s.build.tab == tab;
    let (count, def) = match tab {
        WorkspaceTab::Equipment => (s.build.item_count(), &icons::SHIELD),
        WorkspaceTab::Skills => (s.build.skill_count(), &icons::SPARKLES),
        WorkspaceTab::PassiveTree => (s.build.passive_count(), &icons::NETWORK),
    };
    let bound = match tab {
        WorkspaceTab::Equipment => MAX_ITEMS,
        WorkspaceTab::Skills => MAX_SKILLS,
        WorkspaceTab::PassiveTree => MAX_PASSIVES,
    };
    debug_assert!(count <= bound, "a tab count stays inside its bound");
    let label = if count > 0 {
        format!("{} ({count})", tab.label())
    } else {
        tab.label().to_owned()
    };
    assert!(!label.is_empty(), "a tab has a label");
    debug_assert!(label.starts_with(tab.label()));
    debug_assert!(WorkspaceTab::ALL.contains(&tab));
    el().key(tab.key())
        .role("tab")
        .label(label.clone())
        .focusable(true)
        .press_on_return()
        .h(26.0)
        .px(10.0)
        .gap(5.0)
        .center_y()
        .radius(3.0)
        .fill(if active {
            t.panel_alt
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(t.panel)
        .press_fill(t.selection)
        .focus_border(t.focus)
        .on_press(move |s: &mut AppState| s.build.tab = tab)
        .child(icons::glyph(
            def,
            12.0,
            if active { t.gold } else { t.text_muted },
        ))
        .child(
            text(label)
                .font(theme::body(11.0, if active { 600.0 } else { 500.0 }))
                .color(if active { t.gold_bright } else { t.text_muted }),
        )
}

pub fn stats_strip(s: &AppState, t: &Theme) -> El {
    let Some(variant) = &s.build.active_variant else {
        return el().key("stats-strip").h(0.0);
    };
    debug_assert!(variant.stats.dps.is_finite(), "dps is a real number");
    debug_assert!(variant.stats.dps >= 0.0, "dps is never negative");
    let mut strip = row()
        .key("stats-strip")
        .w_full()
        .h(30.0)
        .px(10.0)
        .gap(12.0)
        .center_y()
        .fill(t.sidebar)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(stat("DPS", &variant.stats.formatted_dps(), t))
        .child(stat("Life", &variant.stats.life.to_string(), t))
        .child(stat("ES", &variant.stats.energy_shield.to_string(), t))
        .child(stat("Spirit", &variant.stats.spirit.to_string(), t))
        .child(stat("EHP", &variant.stats.ehp.to_string(), t))
        .child(el().grow(1.0));
    for (name, value) in variant.stats.resistances.entries() {
        let ink = if value < 0 {
            t.danger
        } else if value < 75 {
            t.warning
        } else {
            t.success
        };
        strip = strip.child(widgets::badge(
            format!("resist-{name}"),
            &format!("{name} {value}%"),
            ink,
            t,
        ));
    }
    strip
}

fn stat(label: &str, value: &str, t: &Theme) -> El {
    assert!(!label.is_empty(), "a stat needs a label");
    row()
        .gap(4.0)
        .center_y()
        .child(
            text(label.to_owned())
                .font(theme::body(10.0, 400.0))
                .color(t.text_muted),
        )
        .child(
            text(value.to_owned())
                .font(theme::mono(11.0, 600.0))
                .color(t.gold_bright),
        )
}

pub fn stage(s: &AppState, t: &Theme) -> El {
    let content = if !s.build.has_build() {
        widgets::empty_state(
            "build-empty",
            &icons::SWORDS,
            "No build imported",
            "Import a PoB2 or Mobalytics build above, or paste an item into the chat.",
            t,
        )
    } else {
        match s.build.tab {
            WorkspaceTab::Equipment => equipment_panel(s, t),
            WorkspaceTab::Skills => skills_panel(s, t),
            WorkspaceTab::PassiveTree => tree_panel(s, t),
        }
    };
    col()
        .key("build-stage")
        .grow(1.0)
        .shrink()
        .h_full()
        .min_h(0.0)
        .fill(t.page)
        .child(content)
}

fn panel_title(title: &'static str, key: &'static str, hint: &'static str, t: &Theme) -> El {
    assert!(!title.is_empty(), "a panel title is shown");
    assert!(!key.is_empty(), "a panel title is addressable");
    debug_assert!(!hint.is_empty(), "a panel hint explains the panel");
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text(title)
                .key(key)
                .font(theme::display(14.0, 600.0))
                .color(t.gold),
        )
        .child(el().grow(1.0))
        .child(
            text(hint)
                .font(theme::body(10.0, 400.0))
                .color(t.text_muted)
                .truncate(),
        )
}

fn equipment_panel(s: &AppState, t: &Theme) -> El {
    let Some(variant) = &s.build.active_variant else {
        return el();
    };
    let mut rows = col().key("paperdoll-grid").w_full().gap(6.0);
    for (row_index, slots) in SLOTS.chunks(3).enumerate() {
        let mut line = row().w_full().gap(6.0);
        for (column, slot) in slots.iter().enumerate() {
            let index = row_index * 3 + column;
            let item = variant.items.iter().find(|item| item.slot == *slot);
            line = line.child(slot_card(index, slot, item, t));
        }
        rows = rows.child(line);
    }
    col()
        .key("paperdoll-panel")
        .w_full()
        .h_full()
        .padding(12.0)
        .gap(8.0)
        .child(panel_title(
            "Equipment",
            "paperdoll-title",
            "Paperdoll container",
            t,
        ))
        .child(rows)
        .child(
            col()
                .key("paperdoll-detail")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(8.0)
                .gap(4.0)
                .radius(4.0)
                .fill(t.panel_deep)
                .border(1.0, t.border)
                .child(
                    text("Item detail")
                        .font(theme::body(11.0, 600.0))
                        .color(t.text),
                )
                .child(
                    text("Select an item slot to inspect it here.")
                        .font(theme::body(10.5, 400.0))
                        .color(t.text_muted)
                        .wrap(),
                ),
        )
}

fn slot_card(index: usize, slot: &'static str, item: Option<&BuildItem>, t: &Theme) -> El {
    assert!(index < SLOTS.len(), "a slot index stays inside the doll");
    assert!(!slot.is_empty(), "a slot is named");
    let (name, ink) = match item {
        Some(item) => (item.name.clone(), rarity_color(item.rarity, t)),
        None => ("Empty".to_owned(), t.text_muted),
    };
    col()
        .key(format!("paperdoll-slot-{index}"))
        .role("button")
        .label(format!("{slot}: {name}"))
        .focusable(true)
        .press_on_return()
        .grow(1.0)
        .shrink()
        .h(58.0)
        .padding(7.0)
        .gap(3.0)
        .radius(4.0)
        .fill(t.panel)
        .border(1.0, t.border)
        .hover_fill(t.panel_alt)
        .press_fill(t.selection)
        .focus_border(t.focus)
        .on_press(move |s: &mut AppState| {
            s.build.paperdoll.selected_slot = Some(slot.to_owned());
        })
        .child(
            text(slot.to_owned())
                .font(theme::body(9.5, 500.0))
                .color(t.text_muted),
        )
        .child(
            text(name)
                .font(theme::body(10.5, 600.0))
                .color(ink)
                .truncate(),
        )
}

fn rarity_color(rarity: Rarity, t: &Theme) -> Color {
    match rarity {
        Rarity::Normal => t.text,
        Rarity::Magic => t.gold_bright,
        Rarity::Rare => t.warning,
        Rarity::Unique => t.danger,
    }
}

fn skills_panel(s: &AppState, t: &Theme) -> El {
    let Some(variant) = &s.build.active_variant else {
        return el();
    };
    let mut list = col().key("skills-panel").w_full().gap(6.0);
    for skill in &variant.skills {
        let mut supports = row().gap(4.0).flex_wrap();
        for support in &skill.supports {
            supports = supports.child(widgets::badge(
                format!("support-{}-{}", skill.name, support),
                support,
                t.gold,
                t,
            ));
        }
        list = list.child(
            col()
                .key(format!("skill-{}", skill.name))
                .w_full()
                .padding(8.0)
                .gap(4.0)
                .radius(4.0)
                .fill(t.panel)
                .border(1.0, t.border)
                .child(
                    row()
                        .gap(6.0)
                        .center_y()
                        .child(icons::glyph(&icons::SPARKLES, 12.0, t.gold))
                        .child(
                            text(skill.name.clone())
                                .font(theme::body(11.5, 600.0))
                                .color(t.text),
                        )
                        .child(el().grow(1.0))
                        .child(
                            text(format!("Lv {}", skill.level))
                                .font(theme::mono(10.0, 500.0))
                                .color(t.text_muted),
                        ),
                )
                .child(supports),
        );
    }
    col()
        .key("skills-stage")
        .w_full()
        .h_full()
        .padding(12.0)
        .gap(8.0)
        .child(panel_title(
            "Skills",
            "skills-title",
            "Skills grid container",
            t,
        ))
        .child(list)
}

fn tree_panel(s: &AppState, t: &Theme) -> El {
    let mut chips = row().gap(4.0).flex_wrap();
    for id in &s.build.tree.selected {
        chips = chips.child(widgets::badge(
            format!("tree-node-{id}"),
            &format!("Node {id}"),
            t.gold,
            t,
        ));
    }
    col()
        .key("tree-panel")
        .w_full()
        .h_full()
        .padding(12.0)
        .gap(8.0)
        .child(panel_title(
            "Passive Tree",
            "tree-title",
            "ZoomPan canvas container",
            t,
        ))
        .child(
            el().key("tree-canvas")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .radius(4.0)
                .fill(t.panel_deep)
                .border(1.0, t.border)
                .center()
                .child(
                    text("The passive tree canvas arrives in a later task.")
                        .font(theme::body(11.0, 400.0))
                        .color(t.text_muted),
                ),
        )
        .child(
            col()
                .key("tree-selected")
                .w_full()
                .gap(4.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    text("Selected nodes")
                        .font(theme::body(10.0, 500.0))
                        .color(t.text_muted),
                )
                .child(chips),
        )
}

pub fn resize_handle(t: &Theme) -> El {
    el().key("resize-handle")
        .role("separator")
        .label("Resize chat pane")
        .focusable(true)
        .w(RESIZE_W)
        .h_full()
        .center()
        .fill(t.border)
        .hover_fill(t.border_accent)
        .focus_border(t.focus)
        .child(icons::glyph(&icons::GRIP_VERTICAL, 10.0, t.text_muted))
}

/// The active variant, when a build is loaded.
pub fn active_variant(s: &AppState) -> Option<&BuildVariant> {
    s.build.active_variant.as_ref()
}
