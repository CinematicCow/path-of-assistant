//! Port of backend/app/weapon_dps.py.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};

const WEAPON_BASES_JSON: &str = include_str!("../../../assets/data/weapon_bases.json");
/// PoB2's `main.defaultItemAffixQuality`: the roll assumed for a range line without a tag.
pub const DEFAULT_RANGE: f64 = 0.5;

// Only local weapon mods: "with Attacks", "to Spells" and similar global wordings never match.
static ADDS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^Adds (\d+) to (\d+) (Physical|Fire|Cold|Lightning|Chaos) Damage$")
        .expect("valid regex")
});
static INCREASED_PHYSICAL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(\d+)% (increased|reduced) Physical Damage$").expect("valid regex")
});
static INCREASED_SPEED_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(\d+)% (increased|reduced) Attack Speed$").expect("valid regex")
});
static FLAT_CRIT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\+(\d+(?:\.\d+)?)% to Critical Hit Chance$").expect("valid regex")
});
static INCREASED_CRIT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(\d+)% (increased|reduced) Critical Hit Chance$").expect("valid regex")
});
static TAG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{[^}]*\}").expect("valid regex"));
static RANGE_TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\{range:([^}]*)\}").expect("valid regex"));
// '(120-160)' but not the roll range of an advanced game copy, which follows its value: '5(4-6)'.
static RANGE_VALUE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([+-]?)\((-?\d+(?:\.\d+)?)-(-?\d+(?:\.\d+)?)\)").expect("valid regex")
});
static NEGATIVE_INCREASED_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"-(\d+(?:\.\d+)?%) (increased|reduced|more|less)\b").expect("valid regex")
});
// Tags the client appends to a mod line; they are English on every client language.
static TRAILING_TAGS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)((?:\s*\((?:implicit|rune|enchant|fractured|desecrated|crafted|augmented)\))+)\s*$",
    )
    .expect("valid regex")
});

/// The five damage types, in the order of the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DamageType {
    Physical,
    Fire,
    Cold,
    Lightning,
    Chaos,
}

impl DamageType {
    pub const ALL: [Self; 5] = [
        Self::Physical,
        Self::Fire,
        Self::Cold,
        Self::Lightning,
        Self::Chaos,
    ];
    pub const ELEMENTS: [Self; 3] = [Self::Fire, Self::Cold, Self::Lightning];

    fn index(self) -> usize {
        match self {
            Self::Physical => 0,
            Self::Fire => 1,
            Self::Cold => 2,
            Self::Lightning => 3,
            Self::Chaos => 4,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Physical => "physical",
            Self::Fire => "fire",
            Self::Cold => "cold",
            Self::Lightning => "lightning",
            Self::Chaos => "chaos",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|damage_type| damage_type.name().eq_ignore_ascii_case(name))
    }
}

/// Base stats of one weapon from `assets/data/weapon_bases.json`.
#[derive(Debug, Clone, Deserialize)]
pub struct WeaponBase {
    #[serde(rename = "type")]
    pub weapon_type: String,
    pub attacks_per_second: f64,
    #[serde(default)]
    pub crit_chance: f64,
    #[serde(default)]
    pub physical_min: f64,
    #[serde(default)]
    pub physical_max: f64,
    #[serde(default)]
    pub fire_min: f64,
    #[serde(default)]
    pub fire_max: f64,
    #[serde(default)]
    pub cold_min: f64,
    #[serde(default)]
    pub cold_max: f64,
    #[serde(default)]
    pub lightning_min: f64,
    #[serde(default)]
    pub lightning_max: f64,
    #[serde(default)]
    pub chaos_min: f64,
    #[serde(default)]
    pub chaos_max: f64,
}

impl WeaponBase {
    fn range(&self, damage_type: DamageType) -> (f64, f64) {
        match damage_type {
            DamageType::Physical => (self.physical_min, self.physical_max),
            DamageType::Fire => (self.fire_min, self.fire_max),
            DamageType::Cold => (self.cold_min, self.cold_max),
            DamageType::Lightning => (self.lightning_min, self.lightning_max),
            DamageType::Chaos => (self.chaos_min, self.chaos_max),
        }
    }
}

static WEAPON_BASES: LazyLock<BTreeMap<String, WeaponBase>> = LazyLock::new(|| {
    serde_json::from_str(WEAPON_BASES_JSON).expect("the embedded weapon_bases.json is valid")
});

/// The weapon base table, keyed by base type name.
pub fn load_weapon_bases() -> &'static BTreeMap<String, WeaponBase> {
    &WEAPON_BASES
}

/// Where the DPS numbers came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    BaseType,
}

/// Tooltip DPS of a weapon, with the JSON field names of the original.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct WeaponDps {
    pub physical_dps: f64,
    pub elemental_dps: f64,
    pub chaos_dps: f64,
    pub total_dps: f64,
    pub attacks_per_second: f64,
    pub critical_hit_chance_pct: f64,
    pub source: Source,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub physical_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub physical_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fire_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fire_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fire_dps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cold_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cold_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cold_dps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lightning_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lightning_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lightning_dps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chaos_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chaos_max: Option<i64>,
}

/// Tooltip DPS of a weapon, or `None` when `base_type` is not a known weapon base.
pub fn weapon_dps_from_base(
    base_type: Option<&str>,
    modifiers: &[String],
    quality: Option<f64>,
) -> Option<WeaponDps> {
    let base = load_weapon_bases().get(base_type.unwrap_or("").trim())?;
    // A non-finite quality has no meaning: treat it like an absent one instead of aborting.
    let quality = finite_or(quality.unwrap_or(0.0), 0.0);
    let mut totals = parse_modifiers(modifiers);
    totals.sanitize();
    let attacks_per_second = finite_or(
        round_half_up(
            base.attacks_per_second * (1.0 + totals.increased_speed / 100.0),
            2,
        ),
        base.attacks_per_second,
    );
    // Quality is its own multiplier on top of local increased Physical Damage, as in PoB2.
    let physical_scale = (1.0 + totals.increased_physical / 100.0) * (1.0 + quality / 100.0);
    let ranges = damage_ranges(base, &totals, physical_scale);
    let physical_dps = dps_of(&ranges, DamageType::Physical, attacks_per_second);
    let elemental_dps = round_half_even(
        DamageType::ELEMENTS
            .iter()
            .map(|damage_type| dps_of(&ranges, *damage_type, attacks_per_second))
            .sum::<f64>(),
        2,
    );
    let chaos_dps = dps_of(&ranges, DamageType::Chaos, attacks_per_second);
    let mut result = WeaponDps {
        physical_dps,
        elemental_dps,
        chaos_dps,
        total_dps: round_half_even(physical_dps + elemental_dps + chaos_dps, 2),
        attacks_per_second,
        critical_hit_chance_pct: finite_or(
            round_half_up(
                (base.crit_chance + totals.flat_crit) * (1.0 + totals.increased_crit / 100.0),
                2,
            ),
            base.crit_chance,
        ),
        source: Source::BaseType,
        ..WeaponDps::default()
    };
    fill_ranges(&mut result, &ranges, attacks_per_second);
    Some(result)
}

/// Turns a PoB2 range line into its rolled value, like PoB2's `itemLib.applyRange`.
pub fn resolve_pob_range(line: &str, default_range: f64) -> String {
    // A non-finite default would spread NaN into every roll; PoB2's default is safe.
    let default_range = finite_or(default_range, DEFAULT_RANGE);
    if !line.contains('(') {
        return line.to_string();
    }
    let factors = range_factors(line, default_range);
    let mut index = 0usize;
    let mut replaced = false;
    let mut out = String::with_capacity(line.len());
    let mut last = 0usize;
    for caps in RANGE_VALUE_RE.captures_iter(line) {
        let whole = caps.get(0).expect("group 0 is always present");
        if preceded_by_number(line, whole.start()) {
            continue;
        }
        let factor = factor_at(&factors, index, default_range);
        index += 1;
        out.push_str(&line[last..whole.start()]);
        out.push_str(&roll_range_value(&caps, factor));
        last = whole.end();
        replaced = true;
    }
    if !replaced {
        return line.to_string();
    }
    out.push_str(&line[last..]);
    let without_range_tag = RANGE_TAG_RE.replace_all(&out, "");
    NEGATIVE_INCREASED_RE
        .replace_all(&without_range_tag, |caps: &Captures<'_>| {
            format!("{} {}", captures_group(caps, 1), antonym(&caps[2]))
        })
        .into_owned()
}

#[derive(Debug, Clone, Copy, Default)]
struct AddedDamage {
    min: f64,
    max: f64,
}

#[derive(Debug, Clone, Copy, Default)]
struct ModTotals {
    added: [AddedDamage; 5],
    increased_physical: f64,
    increased_speed: f64,
    flat_crit: f64,
    increased_crit: f64,
}

impl ModTotals {
    /// Drops non-finite contributions. An absurd number in a mod is ignored, not fatal.
    fn sanitize(&mut self) {
        for added in &mut self.added {
            added.min = finite_or(added.min, 0.0);
            added.max = finite_or(added.max, 0.0);
        }
        self.increased_physical = finite_or(self.increased_physical, 0.0);
        self.increased_speed = finite_or(self.increased_speed, 0.0);
        self.flat_crit = finite_or(self.flat_crit, 0.0);
        self.increased_crit = finite_or(self.increased_crit, 0.0);
    }
}

fn parse_modifiers(modifiers: &[String]) -> ModTotals {
    let mut totals = ModTotals::default();
    for raw in modifiers {
        let resolved = resolve_pob_range(raw, DEFAULT_RANGE);
        let without_tags = TAG_RE.replace_all(&resolved, "");
        let line = split_trailing_tags(without_tags.trim()).0.trim();
        consume_modifier(line, &mut totals);
    }
    totals
}

fn consume_modifier(line: &str, totals: &mut ModTotals) {
    if let Some(caps) = ADDS_RE.captures(line) {
        let damage_type =
            DamageType::from_name(captures_group(&caps, 3)).expect("the regex lists a type");
        let added = &mut totals.added[damage_type.index()];
        added.min += parse_group_f64(&caps, 1);
        added.max += parse_group_f64(&caps, 2);
    } else if let Some(caps) = INCREASED_PHYSICAL_RE.captures(line) {
        totals.increased_physical += signed(captures_group(&caps, 1), captures_group(&caps, 2));
    } else if let Some(caps) = INCREASED_SPEED_RE.captures(line) {
        totals.increased_speed += signed(captures_group(&caps, 1), captures_group(&caps, 2));
    } else if let Some(caps) = FLAT_CRIT_RE.captures(line) {
        totals.flat_crit += parse_group_f64(&caps, 1);
    } else if let Some(caps) = INCREASED_CRIT_RE.captures(line) {
        totals.increased_crit += signed(captures_group(&caps, 1), captures_group(&caps, 2));
    }
}

fn damage_ranges(
    base: &WeaponBase,
    totals: &ModTotals,
    physical_scale: f64,
) -> BTreeMap<DamageType, (i64, i64)> {
    let mut ranges = BTreeMap::new();
    for damage_type in DamageType::ALL {
        let (base_min, base_max) = base.range(damage_type);
        let added = totals.added[damage_type.index()];
        let (mut low, mut high) = (base_min + added.min, base_max + added.max);
        if damage_type == DamageType::Physical {
            low *= physical_scale;
            high *= physical_scale;
        }
        if high > 0.0 {
            ranges.insert(
                damage_type,
                (round_half_up_integer(low), round_half_up_integer(high)),
            );
        }
    }
    ranges
}

fn dps_of(
    ranges: &BTreeMap<DamageType, (i64, i64)>,
    damage_type: DamageType,
    attacks_per_second: f64,
) -> f64 {
    let (low, high) = ranges.get(&damage_type).copied().unwrap_or((0, 0));
    // Convert before adding: low + high overflows i64 at the saturation bound.
    round_half_even((low as f64 + high as f64) / 2.0 * attacks_per_second, 2)
}

fn fill_ranges(
    result: &mut WeaponDps,
    ranges: &BTreeMap<DamageType, (i64, i64)>,
    attacks_per_second: f64,
) {
    for damage_type in DamageType::ALL {
        let Some(&(low, high)) = ranges.get(&damage_type) else {
            continue;
        };
        match damage_type {
            DamageType::Physical => {
                result.physical_min = Some(low);
                result.physical_max = Some(high);
            }
            DamageType::Fire => {
                result.fire_min = Some(low);
                result.fire_max = Some(high);
                result.fire_dps = Some(dps_of(ranges, damage_type, attacks_per_second));
            }
            DamageType::Cold => {
                result.cold_min = Some(low);
                result.cold_max = Some(high);
                result.cold_dps = Some(dps_of(ranges, damage_type, attacks_per_second));
            }
            DamageType::Lightning => {
                result.lightning_min = Some(low);
                result.lightning_max = Some(high);
                result.lightning_dps = Some(dps_of(ranges, damage_type, attacks_per_second));
            }
            DamageType::Chaos => {
                result.chaos_min = Some(low);
                result.chaos_max = Some(high);
            }
        }
    }
}

fn range_factors(text: &str, default_range: f64) -> Vec<f64> {
    let Some(caps) = RANGE_TAG_RE.captures(text) else {
        return Vec::new();
    };
    captures_group(&caps, 1)
        .split(',')
        .map(|part| {
            // Python float() accepts 'nan' and 'inf', then the roll raises. Use the default
            // range for them, like an unparseable tag.
            part.trim()
                .parse::<f64>()
                .ok()
                .filter(|factor| factor.is_finite())
                .unwrap_or(default_range)
        })
        .collect()
}

fn factor_at(factors: &[f64], index: usize, default_range: f64) -> f64 {
    if let Some(factor) = factors.get(index) {
        return *factor;
    }
    if factors.len() == 1 {
        return factors.first().copied().unwrap_or(default_range);
    }
    default_range
}

fn roll_range_value(caps: &Captures<'_>, factor: f64) -> String {
    let sign = caps.get(1).map_or("", |group| group.as_str());
    let low_text = captures_group(caps, 2);
    let high_text = captures_group(caps, 3);
    let low = low_text.parse::<f64>().expect("the regex captures digits");
    let high = high_text.parse::<f64>().expect("the regex captures digits");
    let mut value = low + factor * (high - low);
    if sign == "-" {
        value = -value;
    }
    if !value.is_finite() {
        // Python raises for a non-finite roll; keep the original text instead of aborting.
        return caps
            .get(0)
            .expect("group 0 is always present")
            .as_str()
            .to_string();
    }
    let shown = if low_text.contains('.') || high_text.contains('.') {
        // The game shows at most 2 decimals on a range line.
        format_general(round_symmetric(value * 100.0) as f64 / 100.0)
    } else {
        round_symmetric(value).to_string()
    };
    if sign == "+" && value > 0.0 {
        format!("+{shown}")
    } else {
        shown
    }
}

/// Formats like Python's `:g` with the default precision of 6 significant digits.
fn format_general(value: f64) -> String {
    // Python prints these spellings for non-finite floats; a roll must never abort.
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    let exponent = value.abs().log10().floor() as i32;
    if !(-4..6).contains(&exponent) {
        return format_exponential(value, exponent);
    }
    let decimals = (5 - exponent).max(0) as usize;
    let text = format!("{value:.decimals$}");
    // Rounding 999999.x to six significant digits carries into the next exponent.
    if exponent == 5 && text.trim_start_matches('-') == "1000000" {
        return format_exponential(value, 6);
    }
    trim_trailing_zeros(text)
}

fn format_exponential(value: f64, exponent: i32) -> String {
    let mantissa = value / 10f64.powi(exponent);
    let text = trim_trailing_zeros(format!("{mantissa:.5}"));
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{text}e{sign}{:02}", exponent.abs())
}

fn trim_trailing_zeros(text: String) -> String {
    if !text.contains('.') {
        return text;
    }
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

fn antonym(word: &str) -> &'static str {
    match word {
        "increased" => "reduced",
        "reduced" => "increased",
        "more" => "less",
        "less" => "more",
        other => unreachable!("the regex matches a known direction, got {other}"),
    }
}

fn preceded_by_number(text: &str, start: usize) -> bool {
    start > 0 && matches!(text.as_bytes()[start - 1], b'0'..=b'9' | b'.')
}

/// '12% increased Attack Speed (rune)' -> ('12% increased Attack Speed', ' (rune)').
fn split_trailing_tags(line: &str) -> (&str, &str) {
    let Some(found) = TRAILING_TAGS_RE.find(line) else {
        return (line, "");
    };
    if line[..found.start()].trim().is_empty() {
        return (line, "");
    }
    (&line[..found.start()], line[found.start()..].trim_end())
}

fn signed(amount: &str, direction: &str) -> f64 {
    let value = amount.parse::<f64>().expect("the regex captures digits");
    if direction.eq_ignore_ascii_case("reduced") {
        -value
    } else {
        value
    }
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

/// Replaces a non-finite number with a fallback. Item text can carry huge or NaN values.
fn finite_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() { value } else { fallback }
}

/// PoB2's `round()`: `floor(x * 10^dec + 0.5) / 10^dec`.
fn round_half_up(value: f64, decimals: u32) -> f64 {
    assert!(decimals <= 6, "weapon rounding keeps at most 6 decimals");
    if !value.is_finite() {
        // Keep the invalid value; the caller substitutes a fallback with `finite_or`.
        return value;
    }
    let factor = 10f64.powi(decimals as i32);
    // The tiny epsilon keeps binary noise (1.2 * 1.075 = 1.2899999...) from flipping a .5 case.
    (value * factor + 0.5 + 1e-9).floor() / factor
}

/// PoB2's rounding to a whole number, half away from zero.
fn round_half_up_integer(value: f64) -> i64 {
    // Python's int() keeps arbitrary precision; the i64 result saturates at its bounds,
    // and a non-finite roll (inf or NaN) has no other safe value.
    saturate_i64((value + 0.5 + 1e-9).floor())
}

/// PoB2's `roundSymmetric()`: half away from zero.
fn round_symmetric(value: f64) -> i64 {
    let rounded = if value >= 0.0 {
        (value + 0.5 + 1e-9).floor()
    } else {
        (value - 0.5 - 1e-9).ceil()
    };
    // Python raises ValueError/OverflowError for NaN and infinity; a shown value saturates.
    saturate_i64(rounded)
}

/// Converts an integer-valued f64 to i64. Out-of-range values saturate; NaN becomes 0.
fn saturate_i64(value: f64) -> i64 {
    if value.is_nan() {
        return 0;
    }
    if value >= i64::MAX as f64 {
        return i64::MAX;
    }
    if value <= i64::MIN as f64 {
        return i64::MIN;
    }
    value as i64
}

/// Rounds like Python's `round(value, decimals)`: half to even, on the exact binary value.
fn round_half_even(value: f64, decimals: usize) -> f64 {
    assert!(decimals <= 6, "weapon rounding keeps at most 6 decimals");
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
    fn half_up_rounding_matches_pob2() {
        assert_eq!(round_half_up(1.2894999, 2), 1.29);
        assert_eq!(round_half_up(1.234, 2), 1.23);
        assert_eq!(round_half_up(1.235, 2), 1.24);
        assert_eq!(round_half_up_integer(19.4), 19);
        assert_eq!(round_half_up_integer(19.5), 20);
        assert_eq!(round_half_up_integer(19.5000001), 20);
    }

    #[test]
    fn symmetric_rounding_is_half_away_from_zero() {
        assert_eq!(round_symmetric(0.5), 1);
        assert_eq!(round_symmetric(-0.5), -1);
        assert_eq!(round_symmetric(-1.4), -1);
        assert_eq!(round_symmetric(1.4), 1);
    }

    #[test]
    fn huge_and_non_finite_rounding_saturates() {
        assert_eq!(round_half_up_integer(1e19), i64::MAX);
        assert_eq!(round_half_up_integer(-1e19), i64::MIN);
        assert_eq!(round_symmetric(1e19), i64::MAX);
        assert_eq!(round_symmetric(-1e19), i64::MIN);
        assert_eq!(round_symmetric(f64::NAN), 0);
        assert_eq!(round_symmetric(f64::INFINITY), i64::MAX);
        assert_eq!(round_symmetric(f64::NEG_INFINITY), i64::MIN);
    }

    #[test]
    fn half_even_rounding_matches_python_round() {
        assert_eq!(round_half_even(2.675, 2), 2.67);
        assert_eq!(round_half_even(0.125, 2), 0.12);
        assert_eq!(round_half_even(2.5, 0), 2.0);
        assert_eq!(round_half_even(3.5, 0), 4.0);
        assert_eq!(round_half_even(f64::INFINITY, 2), f64::INFINITY);
    }

    #[test]
    fn general_format_matches_python_g() {
        assert_eq!(format_general(2.0), "2");
        assert_eq!(format_general(1.8), "1.8");
        assert_eq!(format_general(0.02), "0.02");
        assert_eq!(format_general(0.01), "0.01");
        assert_eq!(format_general(1234.5), "1234.5");
        assert_eq!(format_general(12.34), "12.34");
        assert_eq!(format_general(999999.0), "999999");
        assert_eq!(format_general(0.0001), "0.0001");
        assert_eq!(format_general(0.00001), "1e-05");
        assert_eq!(format_general(1.5e-7), "1.5e-07");
        assert_eq!(format_general(-1.23456e-5), "-1.23456e-05");
        assert_eq!(format_general(1e6), "1e+06");
        assert_eq!(format_general(999999.9), "1e+06");
        assert_eq!(format_general(0.0), "0");
        assert_eq!(format_general(-2.5), "-2.5");
    }

    #[test]
    fn trailing_tags_are_split_off_a_mod_line() {
        assert_eq!(
            split_trailing_tags("12% increased Attack Speed (rune)"),
            ("12% increased Attack Speed", " (rune)")
        );
        assert_eq!(
            split_trailing_tags("+10 to Strength (implicit) (rune)"),
            ("+10 to Strength", " (implicit) (rune)")
        );
        assert_eq!(split_trailing_tags("plain line"), ("plain line", ""));
        assert_eq!(split_trailing_tags("(rune)"), ("(rune)", ""));
    }

    #[test]
    fn factors_fall_back_like_pob2() {
        assert_eq!(factor_at(&[], 0, DEFAULT_RANGE), DEFAULT_RANGE);
        assert_eq!(factor_at(&[0.25, 0.75], 1, DEFAULT_RANGE), 0.75);
        assert_eq!(factor_at(&[0.25, 0.75], 2, DEFAULT_RANGE), DEFAULT_RANGE);
        assert_eq!(factor_at(&[0.4], 3, DEFAULT_RANGE), 0.4);
        // Python float("abc") raises ValueError, so the default range is used.
        assert_eq!(
            range_factors("{range:abc}(120-160)% increased", DEFAULT_RANGE),
            [DEFAULT_RANGE]
        );
        // Python float() accepts these, then the roll raises; the default range is safer.
        assert_eq!(
            range_factors("{range:NaN}(120-160)% increased", DEFAULT_RANGE),
            [DEFAULT_RANGE]
        );
        assert_eq!(
            range_factors("{range:inf}(120-160)% increased", DEFAULT_RANGE),
            [DEFAULT_RANGE]
        );
    }
}
