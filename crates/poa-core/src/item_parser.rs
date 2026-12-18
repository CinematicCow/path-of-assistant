//! Port of backend/app/item_parser.py.

use std::fmt;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde::Serialize;
use serde_json::{Map, Value};

/// Separator line between the sections of a Ctrl+C item copy.
pub const SECTION_SEP: &str = "--------";
/// Message the API returns when the pasted text is not an item copy.
pub const NOT_AN_ITEM_MESSAGE: &str = "This is not Path of Exile 2 item text. Hover the item \
     in game, press Ctrl+C and paste the copied text.";

const ITEM_CLASS_PREFIXES: [&str; 2] = ["Item Class:", "Eşya Sınıfı:"];
const RARITY_PREFIXES: [&str; 7] = [
    "Rarity:",
    "Nadirlik:",
    "Seltenheit:",
    "Rareté:",
    "Rareza:",
    "Raridade:",
    "Редкость:",
];
const DEFENCE_PREFIXES: [(&str, DefenceKind); 11] = [
    ("Armour:", DefenceKind::Armour),
    ("Zırh:", DefenceKind::Armour),
    ("Evasion Rating:", DefenceKind::EvasionRating),
    ("Kaçınma Puanı:", DefenceKind::EvasionRating),
    ("Kaçınma:", DefenceKind::EvasionRating),
    ("Energy Shield:", DefenceKind::EnergyShield),
    ("Enerji Kalkanı:", DefenceKind::EnergyShield),
    ("Block Chance:", DefenceKind::BlockChance),
    ("Blok Şansı:", DefenceKind::BlockChance),
    ("Spirit:", DefenceKind::Spirit),
    ("Ruh:", DefenceKind::Spirit),
];
const REQUIREMENT_PREFIXES: [&str; 13] = [
    "Requirements:",
    "Requires:",
    "Gerektirdiği:",
    "Gereksinimler:",
    "Level:",
    "Seviye:",
    "Str:",
    "Dex:",
    "Int:",
    "Sockets:",
    "Yuvalar:",
    "Yuva:",
    "Note:",
];
const STATUS_FLAGS: [&str; 6] = [
    "corrupted",
    "unidentified",
    "mirrored",
    "yozlaşmış",
    "tanımlanmamış",
    "aynalanmış",
];
const CONDITIONAL_MOD_PREFIXES: [&str; 1] = ["Bonded:"];
const NOTE_PREFIX: &str = "Not:";

static RANGE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+(?:\.\d+)?)\s*-\s*(\d+(?:\.\d+)?)").expect("valid regex"));
static NUMBER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([+-]?\d+(?:\.\d+)?)").expect("valid regex"));
// Advanced copy prints the roll range after a value: '+78(70-84)'. The digit before the
// parenthesis is kept, so it is captured and put back.
static ROLL_RANGE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d)\(-?\d+(?:[.,]\d+)?--?\d+(?:[.,]\d+)?\)").expect("valid regex")
});
// '{ Prefix Modifier "Hale" (Tier: 3) — Life }' header lines of the advanced copy.
static ADVANCED_HEADER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*\{.*\}\s*$").expect("valid regex"));
static UNSCALABLE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+[—-]\s+Unscalable Value\s*$").expect("valid regex"));
// The first header line of an item copy in any client language.
static HEADER_LABEL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^[^\s:：{}\[\]"'<>=/\\][^:：{}\[\]"<>=/\\]{0,40}[:：]\s*\S"#)
        .expect("valid regex")
});
// A 'Label: value' line whose value has a number: 'Item Level: 79', 'Stack Size: 3/20'.
static NUMERIC_LABEL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[^:：]{1,40}[:：].*\d").expect("valid regex"));
// A question mark, or the Turkish question particle as a word: "takayım mı", "iyi mi".
static QUESTION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\?|\bm[ıiuü]",
        r"(?:y[ıiuü][mz]|s[ıiuü]n(?:[ıiuü]z)?)?\b"
    ))
    .expect("valid regex")
});

struct ResistancePatterns {
    fire: Regex,
    cold: Regex,
    lightning: Regex,
    chaos: Regex,
    all_elemental: Regex,
}

static RESISTANCE_PATTERNS: LazyLock<ResistancePatterns> = LazyLock::new(|| ResistancePatterns {
    fire: Regex::new(r"(?i)(?:\+(\d+)% to Fire Resistance|Ateş Direncine %\+?(\d+))")
        .expect("valid regex"),
    cold: Regex::new(r"(?i)(?:\+(\d+)% to Cold Resistance|Soğuk Direncine %\+?(\d+))")
        .expect("valid regex"),
    lightning: Regex::new(concat!(
        r"(?i)(?:\+(\d+)% to Lightning Resistance",
        r"|Yıldırım Direncine %\+?(\d+))"
    ))
    .expect("valid regex"),
    chaos: Regex::new(r"(?i)(?:\+(\d+)% to Chaos Resistance|Kaos Direncine %\+?(\d+))")
        .expect("valid regex"),
    all_elemental: Regex::new(
        r"(?i)(?:\+(\d+)% to all Elemental Resistances|Tüm Elemental Dirençlere %\+?(\d+))",
    )
    .expect("valid regex"),
});

struct HighlightPatterns {
    max_life: Regex,
    max_mana: Regex,
    max_es: Regex,
    spirit: Regex,
    movement_speed: Regex,
}

static HIGHLIGHT_PATTERNS: LazyLock<HighlightPatterns> = LazyLock::new(|| HighlightPatterns {
    max_life: Regex::new(r"(?i)\+(\d+) to maximum Life").expect("valid regex"),
    max_mana: Regex::new(r"(?i)\+(\d+) to maximum Mana").expect("valid regex"),
    max_es: Regex::new(r"(?i)\+(\d+) to maximum Energy Shield").expect("valid regex"),
    spirit: Regex::new(r"(?i)\+(\d+) to Spirit").expect("valid regex"),
    movement_speed: Regex::new(r"(?i)(\d+)% increased Movement Speed").expect("valid regex"),
});

// Lower-cased header labels of every known client language. The only shipped text table is
// Turkish, and its Item Class and Rarity labels ('Eşya Sınıfı', 'Nadirlik') are already in the
// prefix lists above, so loading the table cannot add a label here.
static ITEM_CLASS_LABELS: LazyLock<Vec<String>> =
    LazyLock::new(|| header_labels(&ITEM_CLASS_PREFIXES));
static RARITY_LABELS: LazyLock<Vec<String>> = LazyLock::new(|| header_labels(&RARITY_PREFIXES));

/// One parsed item, with the JSON field names of the original API.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Item {
    pub item_class: Option<String>,
    pub rarity: Option<String>,
    pub name: Option<String>,
    pub base_type: Option<String>,
    pub item_level: Option<i64>,
    pub quality: i64,
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub properties: Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dps: Option<ItemDps>,
    #[serde(skip_serializing_if = "Defences::is_empty")]
    pub defences: Defences,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resistances: Option<Resistances>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highlights: Option<Highlights>,
    pub mods: Vec<String>,
}

/// Weapon DPS block computed from the damage lines of a copy.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ItemDps {
    pub physical_dps: f64,
    pub elemental_dps: f64,
    pub chaos_dps: f64,
    pub total_dps: f64,
    pub attacks_per_second: f64,
    pub critical_hit_chance_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fire_dps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cold_dps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lightning_dps: Option<f64>,
}

/// Defence values of an armour piece.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Defences {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub armour: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evasion_rating: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub energy_shield: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_chance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spirit: Option<f64>,
}

impl Defences {
    fn set(&mut self, kind: DefenceKind, value: f64) {
        let slot = match kind {
            DefenceKind::Armour => &mut self.armour,
            DefenceKind::EvasionRating => &mut self.evasion_rating,
            DefenceKind::EnergyShield => &mut self.energy_shield,
            DefenceKind::BlockChance => &mut self.block_chance,
            DefenceKind::Spirit => &mut self.spirit,
        };
        *slot = Some(value);
    }

    fn is_empty(&self) -> bool {
        self.armour.is_none()
            && self.evasion_rating.is_none()
            && self.energy_shield.is_none()
            && self.block_chance.is_none()
            && self.spirit.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DefenceKind {
    Armour,
    EvasionRating,
    EnergyShield,
    BlockChance,
    Spirit,
}

/// Resistance totals of the mods, with the elemental sum.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Resistances {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fire: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cold: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lightning: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chaos: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_elemental_res: Option<i64>,
}

/// Key defensive stats of the mods.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Highlights {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_life: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_mana: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_es: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spirit: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub movement_speed: Option<i64>,
}

impl Highlights {
    fn is_empty(&self) -> bool {
        self.max_life.is_none()
            && self.max_mana.is_none()
            && self.max_es.is_none()
            && self.spirit.is_none()
            && self.movement_speed.is_none()
    }
}

/// The item text had no section at all, such as empty or whitespace-only input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseError;

impl ParseError {
    pub const MESSAGE: &'static str = "Empty item text.";
}

impl fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(Self::MESSAGE)
    }
}

impl std::error::Error for ParseError {}

/// Quickly detect whether a string contains a PoE 2 Ctrl+C item block.
pub fn is_poe_item_text(text: &str) -> bool {
    if !text.contains(SECTION_SEP) {
        return false;
    }
    ITEM_CLASS_PREFIXES
        .iter()
        .chain(RARITY_PREFIXES.iter())
        .any(|prefix| text.contains(prefix))
}

/// True for a Ctrl+C item of any client language; false for free text, URLs and JSON.
pub fn looks_like_item_copy(text: &str) -> bool {
    if text.is_empty() || !text.contains(SECTION_SEP) {
        return false;
    }
    let normalized = text.replace("\r\n", "\n");
    let sections: Vec<&str> = normalized.split(SECTION_SEP).collect();
    let header: Vec<&str> = sections[0]
        .split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if header.len() < 2 || header[..2].iter().any(|line| line.contains("://")) {
        return false;
    }
    let item_class_labels = &*ITEM_CLASS_LABELS;
    let rarity_labels = &*RARITY_LABELS;
    if has_label(header[0], item_class_labels) {
        let labels = if has_label(header[1], rarity_labels) || HEADER_LABEL_RE.is_match(header[1]) {
            2
        } else {
            1
        };
        return header.len() > labels;
    }
    if has_label(header[0], rarity_labels) {
        return true;
    }
    if has_label(header[1], rarity_labels) && HEADER_LABEL_RE.is_match(header[0]) {
        return header.len() > 2;
    }
    looks_like_unknown_language_copy(&header, &sections)
}

/// The shape-only check for a client language whose header labels are not known.
fn looks_like_unknown_language_copy(header: &[&str], sections: &[&str]) -> bool {
    if !(3..=4).contains(&header.len()) || sections.len() < 3 {
        return false;
    }
    if !header[..2]
        .iter()
        .all(|line| HEADER_LABEL_RE.is_match(line))
    {
        return false;
    }
    if header[2..]
        .iter()
        .any(|line| line.contains(':') || line.contains('：'))
    {
        return false;
    }
    sections[1..].iter().any(|section| {
        section
            .split('\n')
            .any(|line| NUMERIC_LABEL_RE.is_match(line.trim()))
    })
}

/// True when the line is '<one of the labels>: <value>'.
fn has_label(line: &str, labels: &[String]) -> bool {
    let lowered = line.to_lowercase();
    labels.iter().any(|label| {
        let Some(rest) = lowered.strip_prefix(label.as_str()) else {
            return false;
        };
        let rest = rest.trim_start();
        let mut chars = rest.chars();
        matches!(chars.next(), Some(':') | Some('：')) && !chars.as_str().trim().is_empty()
    })
}

fn header_labels(prefixes: &[&str]) -> Vec<String> {
    let mut labels: Vec<String> = prefixes
        .iter()
        .map(|prefix| prefix.trim_end_matches(':').to_lowercase())
        .collect();
    labels.sort();
    labels.dedup();
    labels
}

/// '1,29' -> '1.29' and '1,234' -> '1234' in a property value. Mod lines are never normalized.
pub fn normalise_property_number(text: &str) -> String {
    decimal_commas_to_points(&strip_thousands_commas(text))
}

fn comma_digit_run(text: &str, index: usize) -> usize {
    text[index + 1..]
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .count()
}

fn is_comma_after_digit(text: &str, index: usize, ch: char) -> bool {
    ch == ',' && index > 0 && text.as_bytes()[index - 1].is_ascii_digit()
}

fn strip_thousands_commas(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (index, ch) in text.char_indices() {
        let thousands = is_comma_after_digit(text, index, ch) && comma_digit_run(text, index) == 3;
        if !thousands {
            out.push(ch);
        }
    }
    out
}

fn decimal_commas_to_points(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (index, ch) in text.char_indices() {
        let decimal =
            is_comma_after_digit(text, index, ch) && matches!(comma_digit_run(text, index), 1 | 2);
        out.push(if decimal { '.' } else { ch });
    }
    out
}

/// A line of the advanced copy as the plain copy shows it.
pub fn strip_advanced_copy(line: &str) -> String {
    let without_rolls = ROLL_RANGE_RE.replace_all(line, "$1");
    let without_unscalable = UNSCALABLE_RE.replace(&without_rolls, "");
    without_unscalable.trim().to_string()
}

/// Deterministically parse one PoE 2 Ctrl+C item block.
pub fn parse_single_item(raw_text: &str) -> Result<Item, ParseError> {
    let cleaned = raw_text.trim().replace("\r\n", "\n");
    let sections = split_sections(&cleaned);
    let header = sections.first().ok_or(ParseError)?;
    let mut item = Item::default();
    fill_header(&mut item, header);
    let mut totals = Totals::default();
    let mut mods = Vec::new();
    for section in &sections[1..] {
        let mut is_meta_section = false;
        let mut section_mods = Vec::new();
        for line in section {
            if consume_meta_line(line, &mut item, &mut totals) {
                is_meta_section = true;
            } else {
                section_mods.push(line.clone());
            }
        }
        if !is_meta_section && !section_mods.is_empty() {
            mods.extend(section_mods);
        }
    }
    item.mods = mods;
    item.dps = totals.compute_dps();
    let (resistances, highlights) = aggregate_mods(&item.mods);
    item.resistances = resistances;
    item.highlights = highlights;
    Ok(item)
}

/// `(item, words the user typed under it)`.
///
/// The game copies an item without blank lines, so a blank line after its last section ends it;
/// so does a question on the next line, which no mod looks like. An item that has blank lines all
/// through it (pasted from a web page) is kept whole.
pub fn split_typed_text(item_text: &str) -> (String, String) {
    let normalized = item_text.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.trim().split('\n').collect();
    let Some(last_sep) = lines.iter().rposition(|line| line.trim() == SECTION_SEP) else {
        return (lines.join("\n"), String::new());
    };
    let mut end = lines.len();
    let checked = (last_sep + 2).min(lines.len());
    if lines[..checked].iter().all(|line| !line.trim().is_empty()) {
        end = lines
            .iter()
            .enumerate()
            .skip(last_sep + 1)
            .find(|(_index, line)| line.trim().is_empty())
            .map_or(end, |(index, _line)| index);
    }
    end = lines
        .iter()
        .enumerate()
        .take(end)
        .skip(last_sep + 1)
        .find(|(_index, line)| QUESTION_RE.is_match(line))
        .map_or(end, |(index, _line)| index);
    let item = lines[..end].join("\n").trim().to_string();
    let typed = lines[end..].join("\n").trim().to_string();
    (item, typed)
}

/// `(item text, parsed item)` for each PoE 2 Ctrl+C item block pasted together.
pub fn parse_poe2_items_with_text(raw_text: &str) -> Vec<(String, Item)> {
    let normalized = raw_text.replace("\r\n", "\n");
    let normalized = normalized.trim();
    if normalized.is_empty() {
        return Vec::new();
    }
    let mut items = Vec::new();
    for chunk in split_item_chunks(normalized) {
        let (chunk, _typed) = split_typed_text(chunk);
        if chunk.is_empty() || !is_poe_item_text(&chunk) {
            continue;
        }
        if let Ok(item) = parse_single_item(&chunk) {
            items.push((chunk, item));
        }
    }
    if items.is_empty() && is_poe_item_text(normalized) {
        let (text, _typed) = split_typed_text(normalized);
        if let Ok(item) = parse_single_item(&text) {
            items.push((text, item));
        }
    }
    items
}

/// Parse one or more PoE 2 Ctrl+C item blocks pasted together.
pub fn parse_poe2_items(raw_text: &str) -> Vec<Item> {
    parse_poe2_items_with_text(raw_text)
        .into_iter()
        .map(|(_text, item)| item)
        .collect()
}

fn split_sections(cleaned: &str) -> Vec<Vec<String>> {
    let mut sections = Vec::new();
    for part in cleaned.split(SECTION_SEP) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let mut lines = Vec::new();
        for line in part.split('\n') {
            if line.trim().is_empty() || ADVANCED_HEADER_RE.is_match(line) {
                continue;
            }
            lines.push(strip_advanced_copy(line));
        }
        sections.push(lines);
    }
    sections
}

fn fill_header(item: &mut Item, header: &[String]) {
    let mut remaining: Vec<&str> = Vec::new();
    for line in header {
        if let Some(value) = strip_prefix_any(line, &ITEM_CLASS_PREFIXES) {
            item.item_class = Some(value.trim().to_string());
        } else if let Some(value) = strip_prefix_any(line, &RARITY_PREFIXES) {
            item.rarity = Some(normalize_rarity(value.trim()));
        } else {
            remaining.push(line);
        }
    }
    match remaining.as_slice() {
        [name] => {
            item.name = Some((*name).to_string());
            item.base_type = Some((*name).to_string());
        }
        [name, base, ..] => {
            item.name = Some((*name).to_string());
            item.base_type = Some((*base).to_string());
        }
        [] => {}
    }
}

fn normalize_rarity(raw: &str) -> String {
    let normalized = match raw.to_lowercase().as_str() {
        "nadir" => "Rare",
        "eşsiz" | "benzersiz" => "Unique",
        "büyülü" | "sihirli" => "Magic",
        "normal" => "Normal",
        "para birimi" => "Currency",
        "mücevher" | "taş" => "Gem",
        _ => return raw.to_string(),
    };
    normalized.to_string()
}

#[derive(Debug, Clone, Copy, Default)]
struct Totals {
    physical_avg: f64,
    fire_avg: f64,
    cold_avg: f64,
    lightning_avg: f64,
    untyped_elemental_avg: f64,
    chaos_avg: f64,
    attacks_per_second: Option<f64>,
    critical_hit_chance_pct: Option<f64>,
}

impl Totals {
    fn elemental_avg(&self) -> f64 {
        self.fire_avg + self.cold_avg + self.lightning_avg + self.untyped_elemental_avg
    }

    fn compute_dps(&self) -> Option<ItemDps> {
        let attacks_per_second = self.attacks_per_second?;
        if attacks_per_second == 0.0 {
            return None;
        }
        let elemental_avg = self.elemental_avg();
        if self.physical_avg <= 0.0 && elemental_avg <= 0.0 && self.chaos_avg <= 0.0 {
            return None;
        }
        let physical_dps = round_half_even(self.physical_avg * attacks_per_second, 2);
        let elemental_dps = round_half_even(elemental_avg * attacks_per_second, 2);
        let chaos_dps = round_half_even(self.chaos_avg * attacks_per_second, 2);
        let element_dps = |average: f64| {
            (average > 0.0).then(|| round_half_even(average * attacks_per_second, 2))
        };
        Some(ItemDps {
            physical_dps,
            elemental_dps,
            chaos_dps,
            total_dps: round_half_even(physical_dps + elemental_dps + chaos_dps, 2),
            attacks_per_second,
            critical_hit_chance_pct: self.critical_hit_chance_pct,
            fire_dps: element_dps(self.fire_avg),
            cold_dps: element_dps(self.cold_avg),
            lightning_dps: element_dps(self.lightning_avg),
        })
    }
}

fn consume_meta_line(line: &str, item: &mut Item, totals: &mut Totals) -> bool {
    if consume_damage_line(line, item, totals) {
        return true;
    }
    if consume_defence_line(line, item) {
        return true;
    }
    if starts_with_any(line, &["Item Level:", "Eşya Seviyesi:"]) {
        if let Some(value) = extract_first_float(line) {
            item.item_level = Some(truncate_to_i64(value));
        }
        return true;
    }
    if starts_with_any(line, &REQUIREMENT_PREFIXES) || line.starts_with(NOTE_PREFIX) {
        return true;
    }
    let lowered = line.to_lowercase();
    if STATUS_FLAGS.contains(&lowered.as_str()) {
        item.properties.insert(lowered, Value::Bool(true));
        return true;
    }
    false
}

fn consume_damage_line(line: &str, item: &mut Item, totals: &mut Totals) -> bool {
    if starts_with_any(line, &["Quality:", "Kalite:"]) {
        if let Some(value) = extract_first_float(line) {
            item.quality = truncate_to_i64(value);
        }
        return true;
    }
    if starts_with_any(line, &["Physical Damage:", "Fiziksel Hasar:"]) {
        totals.physical_avg = average_ranges(line);
        insert_property(item, line, "physical_damage");
        return true;
    }
    if starts_with_any(line, &["Fire Damage:", "Ateş Hasarı:"]) {
        totals.fire_avg += average_ranges(line);
        insert_property(item, line, "fire_damage");
        return true;
    }
    if starts_with_any(line, &["Cold Damage:", "Soğuk Hasarı:"]) {
        totals.cold_avg += average_ranges(line);
        insert_property(item, line, "cold_damage");
        return true;
    }
    if starts_with_any(line, &["Lightning Damage:", "Yıldırım Hasarı:"]) {
        totals.lightning_avg += average_ranges(line);
        insert_property(item, line, "lightning_damage");
        return true;
    }
    if starts_with_any(line, &["Elemental Damage:", "Elemental Hasar:"]) {
        totals.untyped_elemental_avg += average_ranges(line);
        insert_property(item, line, "elemental_damage");
        return true;
    }
    if starts_with_any(line, &["Chaos Damage:", "Kaos Hasarı:"]) {
        totals.chaos_avg += average_ranges(line);
        insert_property(item, line, "chaos_damage");
        return true;
    }
    if starts_with_any(line, &["Attacks per Second:", "Saniye Başına Saldırı:"]) {
        let aps = extract_first_float(value_after_colon(line));
        totals.attacks_per_second = aps;
        if let Some(aps) = aps {
            item.properties
                .insert("attacks_per_second".to_string(), Value::from(aps));
        }
        return true;
    }
    if starts_with_any(
        line,
        &[
            "Critical Hit Chance:",
            "Critical Strike Chance:",
            "Kritik Vuruş Şansı:",
        ],
    ) {
        let crit = extract_first_float(value_after_colon(line));
        totals.critical_hit_chance_pct = crit;
        if let Some(crit) = crit {
            item.properties
                .insert("critical_hit_chance_pct".to_string(), Value::from(crit));
        }
        return true;
    }
    false
}

fn consume_defence_line(line: &str, item: &mut Item) -> bool {
    let Some((_prefix, kind)) = DEFENCE_PREFIXES
        .iter()
        .find(|(prefix, _kind)| line.starts_with(prefix))
    else {
        return false;
    };
    if let Some(value) = extract_first_float(value_after_colon(line)) {
        item.defences.set(*kind, value);
    }
    true
}

fn insert_property(item: &mut Item, line: &str, key: &str) {
    item.properties
        .insert(key.to_string(), Value::from(value_after_colon(line).trim()));
}

fn value_after_colon(line: &str) -> &str {
    line.split_once(':').map_or("", |(_label, value)| value)
}

fn starts_with_any(line: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|prefix| line.starts_with(prefix))
}

fn strip_prefix_any<'a>(line: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes.iter().find_map(|prefix| line.strip_prefix(prefix))
}

fn average_ranges(text: &str) -> f64 {
    let mut total = 0.0;
    for caps in RANGE_RE.captures_iter(text) {
        let low = parse_group_f64(&caps, 1);
        let high = parse_group_f64(&caps, 2);
        total += (low + high) / 2.0;
    }
    total
}

fn extract_first_float(text: &str) -> Option<f64> {
    let normalized = normalise_property_number(text);
    NUMBER_RE
        .captures(&normalized)
        .map(|caps| parse_group_f64(&caps, 1))
}

fn captures_group<'a>(caps: &'a Captures<'_>, index: usize) -> &'a str {
    caps.get(index)
        .expect("the regex always fills this group")
        .as_str()
}

fn parse_group_f64(caps: &Captures<'_>, index: usize) -> f64 {
    captures_group(caps, index)
        .parse::<f64>()
        .expect("the regex captures digits")
}

/// Truncates toward zero like Python's `int(float)`. Values beyond `i64` saturate; Python
/// raises OverflowError for them instead. NaN has no integer and becomes zero.
fn truncate_to_i64(value: f64) -> i64 {
    if value.is_nan() {
        return 0;
    }
    value as i64
}

fn split_item_chunks(text: &str) -> Vec<&str> {
    let mut starts = vec![0usize];
    for (index, _) in text.match_indices('\n') {
        let start = index + 1;
        if starts_item_block(&text[start..]) {
            starts.push(start);
        }
    }
    let mut chunks = Vec::with_capacity(starts.len());
    let mut previous = 0usize;
    for start in starts.into_iter().skip(1) {
        chunks.push(&text[previous..start]);
        previous = start;
    }
    chunks.push(&text[previous..]);
    chunks
}

fn starts_item_block(text: &str) -> bool {
    starts_with_any(text, &ITEM_CLASS_PREFIXES)
}

fn aggregate_mods(mods: &[String]) -> (Option<Resistances>, Option<Highlights>) {
    let mut fire = 0i64;
    let mut cold = 0i64;
    let mut lightning = 0i64;
    let mut chaos = 0i64;
    let mut highlights = Highlights::default();
    for line in mods {
        if starts_with_any(line, &CONDITIONAL_MOD_PREFIXES) {
            continue;
        }
        let resistance = &*RESISTANCE_PATTERNS;
        if let Some(value) = matched_value(&resistance.all_elemental, line) {
            fire = fire.saturating_add(value);
            cold = cold.saturating_add(value);
            lightning = lightning.saturating_add(value);
        }
        if let Some(value) = matched_value(&resistance.fire, line) {
            fire = fire.saturating_add(value);
        }
        if let Some(value) = matched_value(&resistance.cold, line) {
            cold = cold.saturating_add(value);
        }
        if let Some(value) = matched_value(&resistance.lightning, line) {
            lightning = lightning.saturating_add(value);
        }
        if let Some(value) = matched_value(&resistance.chaos, line) {
            chaos = chaos.saturating_add(value);
        }
        let key_stats = &*HIGHLIGHT_PATTERNS;
        accumulate(&mut highlights.max_life, &key_stats.max_life, line);
        accumulate(&mut highlights.max_mana, &key_stats.max_mana, line);
        accumulate(&mut highlights.max_es, &key_stats.max_es, line);
        accumulate(&mut highlights.spirit, &key_stats.spirit, line);
        accumulate(
            &mut highlights.movement_speed,
            &key_stats.movement_speed,
            line,
        );
    }
    let has_resistance = fire > 0 || cold > 0 || lightning > 0 || chaos > 0;
    // Python ints never overflow; i64 sums saturate at the bound.
    let elemental_total = fire.saturating_add(cold).saturating_add(lightning);
    let resistances = has_resistance.then(|| Resistances {
        fire: positive(fire),
        cold: positive(cold),
        lightning: positive(lightning),
        chaos: positive(chaos),
        total_elemental_res: Some(elemental_total),
    });
    let highlights = (!highlights.is_empty()).then_some(highlights);
    (resistances, highlights)
}

fn matched_value(regex: &Regex, line: &str) -> Option<i64> {
    let caps = regex.captures(line)?;
    let text = caps
        .get(1)
        .or_else(|| caps.get(2))
        .expect("one alternative captures the number")
        .as_str();
    Some(text.parse::<f64>().expect("the regex captures digits") as i64)
}

fn accumulate(slot: &mut Option<i64>, regex: &Regex, line: &str) {
    if let Some(value) = matched_value(regex, line) {
        *slot = Some(slot.unwrap_or(0).saturating_add(value));
    }
}

fn positive(value: i64) -> Option<i64> {
    (value > 0).then_some(value)
}

/// Rounds like Python's `round(value, decimals)`: half to even, on the exact binary value.
fn round_half_even(value: f64, decimals: usize) -> f64 {
    assert!(decimals <= 6, "item rounding keeps at most 6 decimals");
    if !value.is_finite() {
        return value;
    }
    let text = format!("{value:.decimals$}");
    text.parse::<f64>().expect("a formatted number parses")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_comma_scanner_matches_the_python_two_pass_order() {
        assert_eq!(
            normalise_property_number("1,29 (augmented)"),
            "1.29 (augmented)"
        );
        assert_eq!(normalise_property_number("1,254"), "1254");
        assert_eq!(normalise_property_number("12,5%"), "12.5%");
        assert_eq!(normalise_property_number("1,2345"), "1,2345");
        assert_eq!(normalise_property_number("1,23,456"), "1,23456");
        assert_eq!(normalise_property_number("1,234,567"), "1234567");
        assert_eq!(normalise_property_number("1,234,56"), "1234.56");
        assert_eq!(
            normalise_property_number("no numbers here"),
            "no numbers here"
        );
        assert_eq!(normalise_property_number(""), "");
        assert_eq!(normalise_property_number("Şimşek: 1,29"), "Şimşek: 1.29");
    }

    #[test]
    fn round_half_even_matches_python_round() {
        assert_eq!(round_half_even(2.675, 2), 2.67);
        assert_eq!(round_half_even(0.125, 2), 0.12);
        assert_eq!(round_half_even(2.5, 0), 2.0);
        assert_eq!(round_half_even(3.5, 0), 4.0);
        assert_eq!(round_half_even(-2.5, 0), -2.0);
        assert_eq!(round_half_even(f64::INFINITY, 2), f64::INFINITY);
    }

    #[test]
    fn header_labels_cover_the_built_in_prefixes() {
        assert_eq!(&*ITEM_CLASS_LABELS, &["eşya sınıfı", "item class"]);
        assert!(RARITY_LABELS.iter().any(|label| label == "редкость"));
        assert_eq!(RARITY_LABELS.len(), 7);
    }
}
