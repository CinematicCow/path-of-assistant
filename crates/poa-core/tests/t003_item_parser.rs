//! T-003: port of backend/tests/test_item_parser.py plus boundary cases.

use poa_core::item_parser::{
    NOT_AN_ITEM_MESSAGE, ParseError, is_poe_item_text, looks_like_item_copy,
    normalise_property_number, parse_poe2_items, parse_poe2_items_with_text, parse_single_item,
};

const SAMPLE_BOW: &str = "Item Class: Bows
Rarity: Rare
Storm Song
Dualstring Bow
--------
Quality: +20% (augmented)
Physical Damage: 80-160 (augmented)
Lightning Damage: 10-90 (augmented)
Critical Hit Chance: 6.50%
Attacks per Second: 1.50 (augmented)
--------
Requirements:
Level: 62
Dex: 148
--------
Sockets: S S
--------
Item Level: 75
--------
Bow Attacks fire an additional Arrow (implicit)
--------
112% increased Physical Damage
Adds 10 to 90 Lightning Damage
25% increased Attack Speed
+28% to Lightning Resistance
";

const SAMPLE_TURKISH_HELM: &str = r#"Eşya Sınıfı: Başlık
Nadirlik: Nadir
Zebella Güneşlik
Asker Büyük Miğferi
--------
Zırh: 154 (augmented)
--------
Gerektirdiği: Seviye 12, 19 Kuv
--------
Eşya Seviyesi: 19
--------
{ Ön Ek Değiştirici "Çivili" (Kademe: 7) — Zırh }
Zırha +52(28-56)
{ Ön Ek Değiştirici "Pekiştirilmiş" (Kademe: 7) — Zırh }
%17(15-26) zırh artışı
{ Son Ek Değiştirici "Bulut" (Kademe: 8) — Elemental, Yıldırım, Direnç }
Yıldırım Direncine %+7(6-10)
{ Son Ek Değiştirici "Parlaklık" (Kademe: 3) — Saldırı }
İsabet oranına +17(10-20)
%5 ışık yarıçapı artışı
"#;

const RING_PLAIN: &str = "Item Class: Rings
Rarity: Rare
Viper Loop
Ruby Ring
--------
Requires: Level 40
--------
Item Level: 79
--------
+28% to Fire Resistance (implicit)
--------
+78 to maximum Life
+12% to Cold Resistance
+34% to Lightning Resistance
+9% to all Elemental Resistances
";

const RING_ADVANCED: &str = r#"Item Class: Rings
Rarity: Rare
Viper Loop
Ruby Ring
--------
Requires: Level 40
--------
Item Level: 79
--------
{ Implicit Modifier — Elemental, Fire, Resistance }
+28(20-30)% to Fire Resistance (implicit)
--------
{ Prefix Modifier "Rotund" (Tier: 3) — Life }
+78(70-84) to maximum Life
{ Suffix Modifier "of the Seal" (Tier: 6) — Elemental, Cold, Resistance }
+12(11-15)% to Cold Resistance
{ Suffix Modifier "of Grounding" (Tier: 3) — Elemental, Lightning, Resistance }
+34(31-35)% to Lightning Resistance
{ Suffix Modifier "of the Kaleidoscope" (Tier: 4) — Elemental, Resistance }
+9(9-11)% to all Elemental Resistances
"#;

const SPEAR_PLAIN: &str = "Item Class: Spears
Rarity: Rare
Doom Spike
Hunting Spear
--------
Quality: +20% (augmented)
Physical Damage: 80-160 (augmented)
Fire Damage: 10-20 (augmented)
Critical Hit Chance: 5.00%
Attacks per Second: 1.60 (augmented)
--------
Item Level: 70
--------
120% increased Physical Damage
Adds 10 to 20 Fire Damage
8% increased Attack Speed
+1.5% to Critical Hit Chance
-15 to Spirit
25% increased Movement Speed
";

const SPEAR_ADVANCED: &str = r#"Item Class: Spears
Rarity: Rare
Doom Spike
Hunting Spear
--------
Quality: +20% (augmented)
Physical Damage: 80-160 (augmented)
Fire Damage: 10-20 (augmented)
Critical Hit Chance: 5.00%
Attacks per Second: 1.60 (augmented)
--------
Item Level: 70
--------
{ Prefix Modifier "Merciless" (Tier: 2) — Damage, Physical, Attack }
120(110-134)% increased Physical Damage
{ Prefix Modifier "Flaming" (Tier: 6) — Damage, Elemental, Fire, Attack }
Adds 10(8-12) to 20(15-22) Fire Damage
{ Suffix Modifier "of Skill" (Tier: 7) — Attack, Speed }
8(8-10)% increased Attack Speed
{ Suffix Modifier "of Ire" (Tier: 5) — Attack, Critical }
+1.5(1.01-1.5)% to Critical Hit Chance
{ Suffix Modifier "of Draining" (Tier: 1) }
-15(-20--10) to Spirit
{ Suffix Modifier "of Haste" (Tier: 2) — Speed }
25(24-26)% increased Movement Speed — Unscalable Value
"#;

const ARMOUR_PLAIN: &str = "Item Class: Body Armours
Rarity: Rare
Grim Shell
Soldier Cuirass
--------
Quality: +12% (augmented)
Armour: 1,254 (augmented)
Energy Shield: 96 (augmented)
--------
Requires: Level 45, 60 Str
--------
Item Level: 52
--------
+85 to Armour
40% increased Armour and Energy Shield
+64 to maximum Life
+23% to Chaos Resistance
+31 to maximum Mana
";

const ARMOUR_ADVANCED: &str = r#"Item Class: Body Armours
Rarity: Rare
Grim Shell
Soldier Cuirass
--------
Quality: +12% (augmented)
Armour: 1,254 (augmented)
Energy Shield: 96 (augmented)
--------
Requires: Level 45, 60 Str
--------
Item Level: 52
--------
{ Prefix Modifier "Reinforced" (Tier: 5) — Defences }
+85(71-102) to Armour
{ Prefix Modifier "Pilgrim's" (Tier: 4) — Defences }
40(39-44)% increased Armour and Energy Shield
{ Prefix Modifier "Stout" (Tier: 6) — Life }
+64(55-69) to maximum Life
{ Suffix Modifier "of Banishment" (Tier: 2) — Chaos, Resistance }
+23(20-23)% to Chaos Resistance
{ Suffix Modifier "of Savvy" (Tier: 7) — Mana }
+31(25-34) to maximum Mana
"#;

const RING: &str = "Item Class: Rings
Rarity: Rare
Corpse Turn
Topaz Ring
--------
Item Level: 30
--------
+46 to maximum Life";

fn single(text: &str) -> poa_core::item_parser::Item {
    let mut items = parse_poe2_items(text);
    assert_eq!(items.len(), 1, "one item expected");
    items.remove(0)
}

#[test]
fn detects_poe_item_text() {
    assert!(is_poe_item_text(SAMPLE_BOW));
    assert!(!is_poe_item_text("What is the best Deadeye bow build?"));
}

#[test]
fn parses_bow_dps_deterministically() {
    let bow = single(SAMPLE_BOW);
    assert_eq!(bow.item_class.as_deref(), Some("Bows"));
    assert_eq!(bow.rarity.as_deref(), Some("Rare"));
    assert_eq!(bow.name.as_deref(), Some("Storm Song"));
    assert_eq!(bow.base_type.as_deref(), Some("Dualstring Bow"));
    assert_eq!(bow.quality, 20);
    assert_eq!(bow.item_level, Some(75));

    let dps = bow.dps.expect("dps block");
    assert_eq!(dps.physical_dps, 180.0);
    assert_eq!(dps.elemental_dps, 75.0);
    assert_eq!(dps.total_dps, 255.0);
    assert_eq!(dps.attacks_per_second, 1.5);
    assert_eq!(dps.critical_hit_chance_pct, Some(6.5));
    assert_eq!(dps.lightning_dps, Some(75.0));
    assert_eq!(bow.resistances.expect("resistances").lightning, Some(28));
}

#[test]
fn parses_turkish_poe2_item() {
    assert!(is_poe_item_text(SAMPLE_TURKISH_HELM));
    let helm = single(SAMPLE_TURKISH_HELM);
    assert_eq!(helm.item_class.as_deref(), Some("Başlık"));
    assert_eq!(helm.rarity.as_deref(), Some("Rare"));
    assert_eq!(helm.name.as_deref(), Some("Zebella Güneşlik"));
    assert_eq!(helm.base_type.as_deref(), Some("Asker Büyük Miğferi"));
    assert_eq!(helm.item_level, Some(19));
    assert_eq!(helm.defences.armour, Some(154.0));
    assert_eq!(helm.resistances.expect("resistances").lightning, Some(7));
    assert_eq!(helm.mods.len(), 5);
}

#[test]
fn advanced_copy_parses_exactly_like_the_plain_copy() {
    let pairs = [
        (RING_PLAIN, RING_ADVANCED),
        (SPEAR_PLAIN, SPEAR_ADVANCED),
        (ARMOUR_PLAIN, ARMOUR_ADVANCED),
    ];
    for (plain, advanced) in pairs {
        assert_eq!(parse_poe2_items(plain), parse_poe2_items(advanced));
    }

    let ring = single(RING_ADVANCED);
    let highlights = ring.highlights.expect("highlights");
    assert_eq!(highlights.max_life, Some(78));
    let resistances = ring.resistances.expect("resistances");
    assert_eq!(resistances.fire, Some(37));
    assert_eq!(resistances.cold, Some(21));
    assert_eq!(resistances.lightning, Some(43));
    assert_eq!(resistances.total_elemental_res, Some(101));
    assert!(ring.mods.iter().any(|line| line == "+78 to maximum Life"));
    assert!(
        !ring
            .mods
            .iter()
            .any(|line| line.contains('{') || line.contains("(70-84)"))
    );

    let spear = single(SPEAR_ADVANCED);
    let spear_dps = spear.dps.expect("dps");
    assert_eq!(spear_dps.total_dps, 216.0);
    assert_eq!(spear_dps.fire_dps, Some(24.0));
    assert_eq!(
        spear.highlights.expect("highlights").movement_speed,
        Some(25)
    );
    assert!(
        spear
            .mods
            .iter()
            .any(|line| line == "Adds 10 to 20 Fire Damage")
    );
    assert!(spear.mods.iter().any(|line| line == "-15 to Spirit"));
    assert!(
        spear
            .mods
            .iter()
            .any(|line| line == "25% increased Movement Speed")
    );

    let armour = single(ARMOUR_ADVANCED);
    assert_eq!(armour.defences.armour, Some(1254.0));
    assert_eq!(armour.defences.energy_shield, Some(96.0));
    let highlights = armour.highlights.expect("highlights");
    assert_eq!(highlights.max_life, Some(64));
    assert_eq!(highlights.max_mana, Some(31));
    assert_eq!(armour.resistances.expect("resistances").chaos, Some(23));
}

#[test]
fn turkish_decimal_comma_in_property_values() {
    let turkish_bow = "Eşya Sınıfı: Yaylar
Nadirlik: Nadir
Fırtına Şarkısı
Kısa Yay
--------
Fiziksel Hasar: 31-63 (augmented)
Kritik Vuruş Şansı: %5,00
Saniye Başına Saldırı: 1,29 (augmented)
--------
Eşya Seviyesi: 20
--------
Saniyede 1,5 Can Yenilenir
Zırha +1,234
";
    let bow = single(turkish_bow);
    let properties = &bow.properties;
    assert_eq!(properties["attacks_per_second"].as_f64(), Some(1.29));
    assert_eq!(properties["critical_hit_chance_pct"].as_f64(), Some(5.0));
    // Not 47.0, which a comma read as a thousands separator would give.
    assert_eq!(bow.dps.expect("dps").total_dps, 60.63);
    assert_eq!(bow.mods, ["Saniyede 1,5 Can Yenilenir", "Zırha +1,234"]);

    let english = "Item Class: Bows
Rarity: Normal
Shortbow
--------
Physical Damage: 10-20
Attacks per Second: 1.25
--------
Item Level: 3
";
    assert_eq!(single(english).dps.expect("dps").total_dps, 18.75);
    assert_eq!(
        normalise_property_number("1,29 (augmented)"),
        "1.29 (augmented)"
    );
    assert_eq!(normalise_property_number("1,254"), "1254");
    assert_eq!(normalise_property_number("12,5%"), "12.5%");
}

#[test]
fn only_item_copies_look_like_items() {
    let junk = [
        "asdf qwer 1234 !!!",
        "https://example.com/a--------b",
        "{\"a\":1}",
        "",
        "--------",
        "What is better?\n--------\nthis or that",
        "{\"a\": 1,\n\"b\": 2}\n--------\nx",
        "https://poe.ninja/x: y\nline\n--------\nmore",
    ];
    for text in junk {
        assert!(!looks_like_item_copy(text), "{text:?}");
    }
    assert!(looks_like_item_copy(RING_ADVANCED));
    assert!(looks_like_item_copy(SAMPLE_TURKISH_HELM));
    // Unidentified and corrupted items are still items.
    let unidentified = concat!(
        "Item Class: Rings\nRarity: Rare\nRuby Ring\n--------\n",
        "Item Level: 80\n--------\nUnidentified\n",
    );
    assert!(looks_like_item_copy(unidentified));
    let corrupted = "Eşya Sınıfı: Yüzük\nNadirlik: Nadir\nYakut Yüzük\n--------\n\
                     Eşya Seviyesi: 80\n--------\nBozulmuş\n";
    assert!(looks_like_item_copy(corrupted));
    // A client language without known header labels keeps the item shape.
    let korean = concat!(
        "아이템 종류: 반지\n아이템 희귀도: 희귀\n",
        "독사 고리\n루비 반지\n--------\n",
        "아이템 레벨: 79\n--------\n화염 저항 +25%\n",
    );
    assert!(looks_like_item_copy(korean));
    assert!(looks_like_item_copy(&korean.replace(": ", "：")));
    // A language whose Rarity label is known needs no known Item Class label.
    let german = "Gegenstandsklasse: Ringe\nSeltenheit: Selten\nRubinring\n--------\n\
                  Gegenstandsstufe: 80\n";
    assert!(looks_like_item_copy(german));
}

#[test]
fn item_shaped_free_text_is_not_an_item() {
    let look_alikes = [
        "Hello: world\nfoo\n--------\nbar",
        "name: demo\nversion: 2\ndeps:\n  - a\n--------\nport: 80\n--------\nx",
        "name: demo\nversion: 2\n--------\nport: 80\n--------\nx",
        "Ali: selam\nVeli: naber\n--------\nAli: 5 dk sonra gelirim\n--------\nok",
        "Ali: selam\nVeli: naber\niyi\n--------\nsonra konusuruz\n--------\nok",
        "Title: notes\nAuthor: me\nintro\n--------\nLevel: 5",
        "# Heading\nNote: text\n--------\n| a | b |\n--------\ndone",
        "Note: the Rarity: Rare line is missing\nfoo\n--------\nbar",
        "some talk\nmore talk\nRarity: Rare\n--------\nbar",
        "Rarity: Rare\n--------\nbar",
    ];
    for text in look_alikes {
        assert!(!looks_like_item_copy(text), "{text:?}");
    }
    let samples = [
        SAMPLE_BOW,
        SAMPLE_TURKISH_HELM,
        RING_PLAIN,
        RING_ADVANCED,
        SPEAR_PLAIN,
        SPEAR_ADVANCED,
        ARMOUR_PLAIN,
        ARMOUR_ADVANCED,
    ];
    for sample in samples {
        assert!(looks_like_item_copy(sample));
        let crlf = format!("\r\n{}", sample.replace('\n', "\r\n"));
        assert!(looks_like_item_copy(&crlf));
    }
}

#[test]
fn bonded_rune_lines_are_listed_but_not_counted() {
    let text = ARMOUR_PLAIN.replace(
        "+31 to maximum Mana\n",
        "+31 to maximum Mana\n--------\nBonded: +40 to maximum Life (rune)\n\
         Bonded: +10% to Fire Resistance (rune)\n",
    );
    let armour = single(&text);
    assert!(
        armour
            .mods
            .iter()
            .any(|line| line == "Bonded: +40 to maximum Life (rune)")
    );
    assert_eq!(armour.highlights.expect("highlights").max_life, Some(64));
    assert_eq!(armour.resistances.expect("resistances").fire, None);
}

#[test]
fn words_typed_under_an_item_are_not_part_of_it() {
    let typed_suffixes = [
        "\n\nShould I wear this?",
        "\nShould I wear this?",
        "\nShould I wear this? Keep it short.",
        "\nbunu takayım mı",
        "\n\nbunu takayım mı\nyoksa kalsın mı",
        "\r\n\r\nworth it at level 28",
    ];
    for typed in typed_suffixes {
        let items = parse_poe2_items_with_text(&format!("{RING}{typed}"));
        assert_eq!(items.len(), 1, "{typed:?}");
        let (text, item) = &items[0];
        assert_eq!(text.as_str(), RING, "{typed:?}");
        assert_eq!(item.mods, ["+46 to maximum Life"], "{typed:?}");
    }
}

#[test]
fn words_between_two_items_belong_to_neither() {
    let text = format!("{RING}\n\nor this one?\n\n{RING}\n\nwhich is better");
    let items = parse_poe2_items_with_text(&text);
    let texts: Vec<&str> = items.iter().map(|(text, _item)| text.as_str()).collect();
    assert_eq!(texts, [RING, RING]);
}

#[test]
fn item_pasted_with_blank_lines_keeps_every_mod() {
    let spaced = format!("{RING}\n+18% to Fire Resistance").replace('\n', "\n\n");
    let items = parse_poe2_items_with_text(&spaced);
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].1.mods,
        ["+46 to maximum Life", "+18% to Fire Resistance"]
    );
}

#[test]
fn empty_and_whitespace_input_is_rejected() {
    assert!(parse_poe2_items("").is_empty());
    assert!(parse_poe2_items("   \n\t\r\n  ").is_empty());
    assert!(!is_poe_item_text(""));
    assert!(!looks_like_item_copy(""));
    let error = parse_single_item(" \n ").expect_err("empty text is an error");
    assert_eq!(error, ParseError);
    assert_eq!(error.to_string(), "Empty item text.");
    assert_eq!(ParseError::MESSAGE, "Empty item text.");
    assert_eq!(
        NOT_AN_ITEM_MESSAGE,
        "This is not Path of Exile 2 item text. Hover the item in game, \
         press Ctrl+C and paste the copied text."
    );
}

#[test]
fn non_item_prose_is_rejected() {
    let prose = "What is the best Deadeye bow build?
--------
I would use Lightning Arrow.
";
    assert!(parse_poe2_items(prose).is_empty());
}

#[test]
fn repeated_separators_do_not_create_empty_sections() {
    let text = "Item Class: Rings
Rarity: Rare
Ruby Ring
--------
--------
--------
Item Level: 5
--------
+5 to maximum Life
";
    let ring = single(text);
    assert_eq!(ring.item_level, Some(5));
    assert_eq!(ring.mods, ["+5 to maximum Life"]);
}

#[test]
fn oversized_input_is_bounded_and_parsed() {
    let mut text = String::from(
        "Item Class: Rings\nRarity: Rare\nBig Ring\n--------\nItem Level: 1\n--------\n",
    );
    for _ in 0..10_000 {
        text.push_str("+1 to maximum Life\n");
    }
    let ring = single(&text);
    assert_eq!(ring.mods.len(), 10_000);

    let long_line = "x".repeat(1_000_000);
    assert!(!looks_like_item_copy(&long_line));
    assert!(!is_poe_item_text(&long_line));
    assert!(parse_poe2_items(&long_line).is_empty());
}

#[test]
fn header_without_name_lines_has_no_name() {
    let item = single("Rarity: Rare\n--------\nItem Level: 1\n--------\n+1 to maximum Life\n");
    assert_eq!(item.rarity.as_deref(), Some("Rare"));
    assert_eq!(item.name, None);
    assert_eq!(item.base_type, None);
    assert_eq!(item.item_class, None);
}

#[test]
fn status_flags_land_in_properties() {
    let text = "Item Class: Rings\nRarity: Rare\nRuby Ring\n--------\nItem Level: 80\n--------\n\
                Corrupted\nUnidentified\n";
    let ring = single(text);
    assert_eq!(
        ring.properties.get("corrupted"),
        Some(&serde_json::Value::Bool(true))
    );
    assert_eq!(
        ring.properties.get("unidentified"),
        Some(&serde_json::Value::Bool(true))
    );
}

#[test]
fn missing_fields_serialize_as_null_and_empty_blocks_are_omitted() {
    let item = single("Item Class: Rings\nRarity: Rare\n--------\nItem Level: 5\n");
    let value = serde_json::to_value(&item).expect("serializes");
    assert!(value["name"].is_null());
    assert!(value["base_type"].is_null());
    assert_eq!(value["quality"].as_i64(), Some(0));
    assert_eq!(value["mods"].as_array().map(Vec::len), Some(0));
    for omitted in ["properties", "dps", "defences", "resistances", "highlights"] {
        assert!(value.get(omitted).is_none(), "{omitted} must be omitted");
    }
}

#[test]
fn serializes_like_the_python_api_shape() {
    let bow = single(SAMPLE_BOW);
    let actual = serde_json::to_value(&bow).expect("serializes");
    let expected: serde_json::Value = serde_json::from_str(
        r#"{"item_class": "Bows", "rarity": "Rare", "name": "Storm Song",
"base_type": "Dualstring Bow", "item_level": 75, "quality": 20,
"properties": {"physical_damage": "80-160 (augmented)",
"lightning_damage": "10-90 (augmented)", "critical_hit_chance_pct": 6.5,
"attacks_per_second": 1.5},
"dps": {"physical_dps": 180.0, "elemental_dps": 75.0, "chaos_dps": 0.0,
"total_dps": 255.0, "attacks_per_second": 1.5, "critical_hit_chance_pct": 6.5,
"lightning_dps": 75.0},
"resistances": {"lightning": 28, "total_elemental_res": 28},
"mods": ["Bow Attacks fire an additional Arrow (implicit)",
"112% increased Physical Damage", "Adds 10 to 90 Lightning Damage",
"25% increased Attack Speed", "+28% to Lightning Resistance"]}"#,
    )
    .expect("valid json");
    assert_eq!(actual, expected);

    let armour = single(ARMOUR_ADVANCED);
    let actual = serde_json::to_value(&armour).expect("serializes");
    assert_eq!(actual["defences"]["armour"].as_f64(), Some(1254.0));
    assert_eq!(actual["defences"]["energy_shield"].as_f64(), Some(96.0));
    assert_eq!(actual["resistances"]["chaos"].as_i64(), Some(23));
    assert_eq!(
        actual["resistances"]["total_elemental_res"].as_i64(),
        Some(0)
    );
}

#[test]
fn huge_resistance_and_highlight_values_saturate() {
    let huge = "9".repeat(30);
    let text = format!(
        "Item Class: Rings\nRarity: Rare\nRuby Ring\n--------\nItem Level: 1\n--------\n\
         +{huge}% to all Elemental Resistances\n\
         +{huge}% to Fire Resistance\n\
         +{huge}% to Cold Resistance\n\
         +{huge}% to Lightning Resistance\n\
         +{huge}% to Chaos Resistance\n\
         +{huge} to maximum Life\n\
         +{huge} to maximum Mana\n\
         +{huge} to maximum Energy Shield\n\
         +{huge} to Spirit\n\
         {huge}% increased Movement Speed\n"
    );
    let ring = single(&text);
    let resistances = ring.resistances.expect("resistances");
    assert_eq!(resistances.fire, Some(i64::MAX));
    assert_eq!(resistances.cold, Some(i64::MAX));
    assert_eq!(resistances.lightning, Some(i64::MAX));
    assert_eq!(resistances.chaos, Some(i64::MAX));
    assert_eq!(resistances.total_elemental_res, Some(i64::MAX));
    let highlights = ring.highlights.expect("highlights");
    assert_eq!(highlights.max_life, Some(i64::MAX));
    assert_eq!(highlights.max_mana, Some(i64::MAX));
    assert_eq!(highlights.max_es, Some(i64::MAX));
    assert_eq!(highlights.spirit, Some(i64::MAX));
    assert_eq!(highlights.movement_speed, Some(i64::MAX));
}

#[test]
fn huge_item_numbers_do_not_panic() {
    let huge = "9".repeat(400);
    let text = format!(
        "Item Class: Bows\nRarity: Rare\nHuge Bow\nShortbow\n--------\n\
         Quality: +{huge}%\n\
         Physical Damage: {huge}-{huge}\n\
         Critical Hit Chance: {huge}%\n\
         Attacks per Second: {huge}\n\
         --------\nItem Level: {huge}\n--------\n\
         +{huge} to maximum Life\n"
    );
    let item = single(&text);
    assert_eq!(item.quality, i64::MAX);
    assert_eq!(item.item_level, Some(i64::MAX));
    let dps = item.dps.as_ref().expect("dps block");
    assert!(dps.attacks_per_second.is_infinite());
    assert!(dps.physical_dps.is_infinite());
    // Non-finite floats serialize as null; serialization must not fail.
    let _ = serde_json::to_value(&item).expect("serializes");
}

#[test]
fn nan_text_in_item_lines_is_ignored() {
    let text = "Item Class: Rings\nRarity: Rare\nRuby Ring\n--------\n\
                Quality: NaN\nAttacks per Second: NaN\nCritical Hit Chance: NaN\n\
                Physical Damage: NaN-NaN\n--------\nItem Level: 1\n";
    let item = single(text);
    assert_eq!(item.quality, 0);
    assert!(item.dps.is_none());
}

#[test]
fn exponent_notation_is_read_as_its_leading_number() {
    let text = "Item Class: Bows\nRarity: Rare\nShortbow\n--------\n\
                Quality: 1e400%\nAttacks per Second: 1e400\n--------\nItem Level: 1\n";
    let item = single(text);
    // NUMBER_RE reads the leading digits, as the Python original did.
    assert_eq!(item.quality, 1);
    assert_eq!(item.properties["attacks_per_second"].as_f64(), Some(1.0));
}
