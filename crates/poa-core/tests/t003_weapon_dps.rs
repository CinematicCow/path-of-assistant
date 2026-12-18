//! T-003: port of backend/tests/test_weapon_dps.py plus boundary cases.

use poa_core::weapon_dps::{
    DEFAULT_RANGE, load_weapon_bases, resolve_pob_range, weapon_dps_from_base,
};

const EMPYREAN_SIEGE_MODS: &[&str] = &[
    "Rune: Lesser Storm Rune",
    "Rune: Desert Rune",
    "Adds 7 to 11 Fire Damage",
    "Adds 1 to 10 Lightning Damage",
    "Bonded: 30% increased Ignite Magnitude",
    "Bonded: 30% increased Magnitude of Shock you inflict",
    "17% increased Physical Damage",
    "Adds 1 to 6 Lightning Damage",
    "+16 to Accuracy Rating",
    "29% increased Elemental Damage with Attacks",
    "7% increased Attack Speed",
    "Gain 4 Mana per enemy killed",
];

fn mods(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| (*line).to_string()).collect()
}

#[test]
fn weapon_bases_discover_all_weapon_types() {
    let bases = load_weapon_bases();
    assert_eq!(bases.len(), 412);
    let types: std::collections::BTreeSet<&str> = bases
        .values()
        .map(|base| base.weapon_type.as_str())
        .collect();
    assert_eq!(types.len(), 15);
    let recurve = bases.get("Recurve Bow").expect("Recurve Bow is a base");
    assert_eq!(recurve.attacks_per_second, 1.1);
    assert_eq!(recurve.crit_chance, 5.0);
    assert_eq!((recurve.physical_min, recurve.physical_max), (15.0, 31.0));
}

#[test]
fn weapon_dps_matches_pob2_for_an_imported_bow() {
    let dps = weapon_dps_from_base(Some("Recurve Bow"), &mods(EMPYREAN_SIEGE_MODS), Some(8.0))
        .expect("known base");
    assert_eq!(dps.physical_min, Some(19));
    assert_eq!(dps.physical_max, Some(39));
    assert_eq!(dps.attacks_per_second, 1.18);
    assert_eq!(dps.physical_dps, 34.22);
    assert_eq!(dps.elemental_dps, 21.24);
    assert_eq!(dps.total_dps, 55.46);
    assert_eq!(dps.critical_hit_chance_pct, 5.0);
    assert_eq!(dps.fire_min, Some(7));
    assert_eq!(dps.fire_max, Some(11));
    assert_eq!(dps.fire_dps, Some(10.62));
    assert_eq!(dps.lightning_min, Some(2));
    assert_eq!(dps.lightning_max, Some(16));
    assert_eq!(dps.lightning_dps, Some(10.62));
    assert_eq!(dps.cold_min, None);
    assert_eq!(dps.chaos_min, None);
}

#[test]
fn weapon_dps_serializes_like_the_python_api_shape() {
    let dps = weapon_dps_from_base(Some("Recurve Bow"), &mods(EMPYREAN_SIEGE_MODS), Some(8.0))
        .expect("known base");
    let actual = serde_json::to_value(&dps).expect("serializes");
    let expected: serde_json::Value = serde_json::from_str(
        r#"{"physical_dps": 34.22, "elemental_dps": 21.24, "chaos_dps": 0.0,
"total_dps": 55.46, "attacks_per_second": 1.18, "critical_hit_chance_pct": 5.0,
"source": "base_type", "physical_min": 19, "physical_max": 39, "fire_min": 7,
"fire_max": 11, "fire_dps": 10.62, "lightning_min": 2, "lightning_max": 16,
"lightning_dps": 10.62}"#,
    )
    .expect("valid json");
    assert_eq!(actual, expected);
}

#[test]
fn weapon_dps_matches_pob2_for_added_phys_and_attack_speed() {
    let lines = [
        "Adds 5 to 8 Physical Damage",
        "+75 to Accuracy Rating",
        "Adds 9 to 18 Fire Damage",
        "12% increased Attack Speed",
        "+1 to Level of all Projectile Skills",
    ];
    let dps =
        weapon_dps_from_base(Some("Dualstring Bow"), &mods(&lines), Some(0.0)).expect("known base");
    assert_eq!(dps.total_dps, 60.63);
    assert_eq!(dps.physical_dps, 43.22);
}

#[test]
fn weapon_dps_handles_crit_reduced_speed_and_unknown_bases() {
    let lines = [
        "+1.5% to Critical Hit Chance",
        "20% increased Critical Hit Chance",
        "10% reduced Attack Speed",
    ];
    let dps = weapon_dps_from_base(Some("Recurve Bow"), &mods(&lines), None).expect("known base");
    assert_eq!(dps.critical_hit_chance_pct, 7.8);
    assert_eq!(dps.attacks_per_second, 0.99);
    assert!(weapon_dps_from_base(Some("Not A Real Base"), &[], None).is_none());
    assert!(weapon_dps_from_base(Some(""), &[], None).is_none());
    assert!(weapon_dps_from_base(None, &[], None).is_none());
}

#[test]
fn quality_multiplies_local_increased_physical_damage() {
    let lines = mods(&["150% increased Physical Damage"]);
    let dps = weapon_dps_from_base(Some("Recurve Bow"), &lines, Some(20.0)).expect("known base");
    assert_eq!((dps.physical_min, dps.physical_max), (Some(45), Some(93)));
    assert_eq!(dps.physical_dps, 75.9);
    let plain = weapon_dps_from_base(Some("Recurve Bow"), &lines, Some(0.0)).expect("known base");
    assert_eq!(
        (plain.physical_min, plain.physical_max),
        (Some(38), Some(78))
    );
    let only_quality =
        weapon_dps_from_base(Some("Recurve Bow"), &[], Some(20.0)).expect("known base");
    assert_eq!(
        (only_quality.physical_min, only_quality.physical_max),
        (Some(18), Some(37))
    );
}

#[test]
fn pob_range_lines_resolve_to_the_rolled_value() {
    assert_eq!(
        resolve_pob_range(
            "{range:0.5}(120-160)% increased Physical Damage",
            DEFAULT_RANGE
        ),
        "140% increased Physical Damage"
    );
    assert_eq!(
        resolve_pob_range(
            "{range:1}(120-160)% increased Physical Damage",
            DEFAULT_RANGE
        ),
        "160% increased Physical Damage"
    );
    assert_eq!(
        resolve_pob_range(
            "{range:0}{crafted}(120-160)% increased Physical Damage",
            DEFAULT_RANGE
        ),
        "{crafted}120% increased Physical Damage"
    );
    // min + range * (max - min), rounded half away from zero like PoB2.
    assert_eq!(
        resolve_pob_range(
            "{range:0.5}Adds (5-8) to (10-15) Physical Damage",
            DEFAULT_RANGE
        ),
        "Adds 7 to 13 Physical Damage"
    );
    assert_eq!(
        resolve_pob_range(
            "{range:0.25,0.75}Adds (4-8) to (10-18) Fire Damage",
            DEFAULT_RANGE
        ),
        "Adds 5 to 16 Fire Damage"
    );
    assert_eq!(
        resolve_pob_range(
            "{range:0.5}+(1.5-2.5)% to Critical Hit Chance",
            DEFAULT_RANGE
        ),
        "+2% to Critical Hit Chance"
    );
    assert_eq!(
        resolve_pob_range(
            "{range:0.3}+(1.5-2.5)% to Critical Hit Chance",
            DEFAULT_RANGE
        ),
        "+1.8% to Critical Hit Chance"
    );
    assert_eq!(
        resolve_pob_range("{range:0.5}(-10-0)% increased Attack Speed", DEFAULT_RANGE),
        "5% reduced Attack Speed"
    );
}

#[test]
fn pob_range_lines_without_known_ranges_keep_their_text() {
    // No {range} tag: PoB2's default roll. No range at all: the line is untouched.
    assert_eq!(
        resolve_pob_range("(10-20)% increased Attack Speed", DEFAULT_RANGE),
        "15% increased Attack Speed"
    );
    assert_eq!(
        resolve_pob_range("{crafted}17% increased Physical Damage", DEFAULT_RANGE),
        "{crafted}17% increased Physical Damage"
    );
    assert_eq!(
        resolve_pob_range("Adds 5(4-6) to 8(7-11) Physical Damage", DEFAULT_RANGE),
        "Adds 5(4-6) to 8(7-11) Physical Damage"
    );
    assert_eq!(resolve_pob_range("", DEFAULT_RANGE), "");
    assert_eq!(resolve_pob_range("(", DEFAULT_RANGE), "(");
}

#[test]
fn non_finite_range_factors_use_the_default_range() {
    for tag in ["NaN", "inf", "-inf", "1e400"] {
        let line = format!("{{range:{tag}}}(120-160)% increased Physical Damage");
        assert_eq!(
            resolve_pob_range(&line, DEFAULT_RANGE),
            "140% increased Physical Damage",
            "{tag}"
        );
    }
}

#[test]
fn huge_range_endpoints_saturate_without_panicking() {
    assert_eq!(
        resolve_pob_range(
            "(10000000000000000000-10000000000000000000)% increased Physical Damage",
            DEFAULT_RANGE
        ),
        "9223372036854775807% increased Physical Damage"
    );
    let huge = "9".repeat(400);
    let line = format!("{{range:0.5}}({huge}-{huge})% increased Physical Damage");
    let resolved = resolve_pob_range(&line, DEFAULT_RANGE);
    assert!(resolved.contains(&huge), "{resolved}");
}

#[test]
fn pob_item_with_range_lines_counts_them_in_the_weapon_dps() {
    let lines = mods(&[
        "{range:0.5}(120-160)% increased Physical Damage",
        "{range:1}(5-10)% increased Attack Speed",
    ]);
    let dps = weapon_dps_from_base(Some("Recurve Bow"), &lines, Some(20.0)).expect("known base");
    // 15-31 base * 2.4 * 1.2 = 43.2-89.28; 1.1 aps * 1.1 = 1.21
    assert_eq!((dps.physical_min, dps.physical_max), (Some(43), Some(89)));
    assert_eq!(dps.attacks_per_second, 1.21);
}

#[test]
fn huge_finite_added_damage_saturates_instead_of_panicking() {
    let lines = mods(&["Adds 10000000000000000000 to 10000000000000000000 Physical Damage"]);
    let dps = weapon_dps_from_base(Some("Recurve Bow"), &lines, Some(0.0)).expect("known base");
    assert_eq!(dps.physical_min, Some(i64::MAX));
    assert_eq!(dps.physical_max, Some(i64::MAX));
    assert!(dps.physical_dps.is_finite());
    assert!(dps.total_dps.is_finite());
}

#[test]
fn malformed_mods_are_ignored() {
    let lines = mods(&[
        "Adds x to y Fire Damage",
        "increased Physical Damage",
        "",
        "--------",
        "Adds 1000000 to 2000000 Physical Damage",
    ]);
    let dps = weapon_dps_from_base(Some("Recurve Bow"), &lines, None).expect("known base");
    // Only the last line is a valid local mod.
    assert_eq!(dps.physical_min, Some(1000015));
    assert_eq!(dps.physical_max, Some(2000031));
}

#[test]
fn absurd_increased_damage_is_ignored() {
    // A 400-digit percentage parses to infinity; it must not abort the process.
    let huge = format!("{}% increased Physical Damage", "9".repeat(400));
    let dps = weapon_dps_from_base(Some("Recurve Bow"), &[huge], Some(0.0)).expect("known base");
    assert_eq!((dps.physical_min, dps.physical_max), (Some(15), Some(31)));
}

#[test]
fn non_finite_mod_values_are_ignored() {
    let huge = "9".repeat(400);
    let lines = [
        format!("{huge}% increased Attack Speed"),
        format!("{huge}% increased Critical Hit Chance"),
        format!("+{huge}% to Critical Hit Chance"),
        format!("Adds {huge} to {huge} Fire Damage"),
    ];
    let dps = weapon_dps_from_base(Some("Recurve Bow"), &lines, Some(0.0)).expect("known base");
    let plain = weapon_dps_from_base(Some("Recurve Bow"), &[], Some(0.0)).expect("known base");
    assert_eq!(dps, plain);
}

#[test]
fn huge_finite_quality_saturates_damage_endpoints() {
    let dps = weapon_dps_from_base(Some("Recurve Bow"), &[], Some(f64::MAX)).expect("known base");
    assert_eq!(dps.physical_min, Some(i64::MAX));
    assert_eq!(dps.physical_max, Some(i64::MAX));
    assert!(dps.physical_dps.is_finite());
}

#[test]
fn empty_modifier_list_uses_the_base_weapon() {
    let dps = weapon_dps_from_base(Some("Recurve Bow"), &[], Some(0.0)).expect("known base");
    assert_eq!(dps.physical_min, Some(15));
    assert_eq!(dps.physical_max, Some(31));
    assert_eq!(dps.attacks_per_second, 1.1);
    assert_eq!(dps.critical_hit_chance_pct, 5.0);
    assert_eq!(dps.source, poa_core::weapon_dps::Source::BaseType);
    assert_eq!(dps.elemental_dps, 0.0);
    let value = serde_json::to_value(&dps).expect("serializes");
    assert_eq!(value["source"].as_str(), Some("base_type"));
}

#[test]
fn base_type_lookup_trims_whitespace() {
    let padded = weapon_dps_from_base(Some("  Recurve Bow  "), &[], Some(0.0));
    assert!(padded.is_some());
    let blank = weapon_dps_from_base(Some("   "), &[], Some(0.0));
    assert!(blank.is_none());
}

#[test]
fn non_finite_quality_is_ignored() {
    let plain = weapon_dps_from_base(Some("Recurve Bow"), &[], Some(0.0)).expect("known base");
    for quality in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let dps =
            weapon_dps_from_base(Some("Recurve Bow"), &[], Some(quality)).expect("known base");
        assert_eq!(dps, plain, "{quality}");
    }
}

#[test]
fn non_finite_default_range_uses_the_pob2_default() {
    for default_range in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            resolve_pob_range("(120-160)% increased Physical Damage", default_range),
            "140% increased Physical Damage",
            "{default_range}"
        );
    }
}

#[test]
fn huge_range_endpoints_keep_the_line_without_panicking() {
    let huge = "9".repeat(400);
    let line = format!("({huge}-{huge})% increased Physical Damage");
    // Both endpoints overflow to infinity, so the roll is NaN and keeps the original text.
    assert_eq!(resolve_pob_range(&line, DEFAULT_RANGE), line);
    // A finite but enormous factor overflows the roll; the value text is kept.
    let resolved = resolve_pob_range("{range:1e308}(120-160)% increased", DEFAULT_RANGE);
    assert!(resolved.contains("(120-160)"), "{resolved}");
}

#[test]
fn long_modifier_list_is_bounded() {
    let lines: Vec<String> =
        std::iter::repeat_n("7% increased Attack Speed".to_string(), 10_000).collect();
    let dps = weapon_dps_from_base(Some("Recurve Bow"), &lines, Some(0.0)).expect("known base");
    // 1.1 * (1 + 70000 / 100) = 771.1, rounded half up to 2 decimals.
    assert_eq!(dps.attacks_per_second, 771.1);
}
