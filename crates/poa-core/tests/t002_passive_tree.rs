//! Port of the passive tree tests from the Python backend, plus negative cases.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use poa_core::passive_tree::{
    AllocatedPlan, NearbyNodes, NearbyOptions, NearbyResult, PassiveTree, PathPlan,
    PlanFromAllocatedResult, PlanPathResult, SearchOptions, TreeSearchResult,
};

fn tree() -> &'static PassiveTree {
    static TREE: OnceLock<PassiveTree> = OnceLock::new();
    TREE.get_or_init(|| PassiveTree::load_bundled().expect("bundled tree loads"))
}

fn planned_path(result: PlanPathResult) -> PathPlan {
    match result {
        PlanPathResult::Planned(plan) => plan,
        PlanPathResult::Error(error) => panic!("unexpected plan error: {}", error.error),
    }
}

fn planned_allocated(result: PlanFromAllocatedResult) -> AllocatedPlan {
    match result {
        PlanFromAllocatedResult::Planned(plan) => plan,
        PlanFromAllocatedResult::Error(error) => panic!("unexpected plan error: {}", error.error),
    }
}

fn nearby_nodes(result: NearbyResult) -> NearbyNodes {
    match result {
        NearbyResult::Nearby(nodes) => nodes,
        NearbyResult::Error(error) => panic!("unexpected nearby error: {}", error.error),
    }
}

fn plan_path_error(result: PlanPathResult) -> String {
    match result {
        PlanPathResult::Error(error) => error.error,
        PlanPathResult::Planned(plan) => panic!("expected an error, got a plan: {plan:?}"),
    }
}

fn allocated_error(result: PlanFromAllocatedResult) -> String {
    match result {
        PlanFromAllocatedResult::Error(error) => error.error,
        PlanFromAllocatedResult::Planned(plan) => panic!("expected an error, got a plan: {plan:?}"),
    }
}

fn nearby_error(result: NearbyResult) -> String {
    match result {
        NearbyResult::Error(error) => error.error,
        NearbyResult::Nearby(nodes) => panic!("expected an error, got nodes: {nodes:?}"),
    }
}

fn result_ids(result: &TreeSearchResult) -> Vec<String> {
    result
        .results
        .iter()
        .map(|entry| entry.id.clone())
        .collect()
}

const MINI_TREE: &str = r#"{
  "version": "test_1",
  "classes": [{"index": 1, "name": "Ranger", "ascendancies": ["Deadeye"]}],
  "nodes": {
    "1": {"id": "1", "name": "Small", "stats": ["10% increased Life"],
          "x": 1.0, "y": 2.0, "neighbors": ["2", "3"]},
    "2": {"id": "2", "name": "Notable", "isNotable": true,
          "x": 3.0, "y": 4.0, "neighbors": ["1", "3"]},
    "3": {"id": "3", "name": "Ascendancy", "ascendancyName": "Deadeye",
          "x": 5.0, "y": 6.0, "neighbors": ["1", "2"]},
    "4": {"id": "4", "name": "Image", "isOnlyImage": true,
          "x": 7.0, "y": 8.0, "neighbors": ["1"]},
    "5": {"id": "5", "name": "No Position", "neighbors": ["1"]},
    "6": {"id": "6", "name": "Keystone", "isKeystone": true,
          "stats": ["1", "2", "3", "4", "5"],
          "x": 9.0, "y": 10.0, "neighbors": ["1"]},
    "7": {"id": "7", "name": "Jewel", "isJewelSocket": true,
          "x": 11.0, "y": 12.0, "neighbors": ["2"]},
    "8": {"id": "8", "name": "Start", "classesStart": ["Ranger"],
          "x": 13.0, "y": 14.0, "neighbors": ["2"]}
  }
}"#;

const SUMMARY_TREE: &str = r#"{
  "version": "summary_1",
  "nodes": {
    "k": {"id": "k", "name": "Keystone", "isKeystone": true,
          "stats": ["1% increased Life"]},
    "n": {"id": "n", "name": "Notable", "isNotable": true},
    "as": {"id": "as", "name": "Asc Start", "ascendancyName": "Deadeye",
           "isAscendancyStart": true},
    "a": {"id": "a", "name": "Asc Passive", "ascendancyName": "Deadeye",
          "stats": ["5% increased Mana"]},
    "j": {"id": "j", "name": "Jewel", "isJewelSocket": true, "stats": ["jewel stat"]},
    "s": {"id": "s", "name": "Start", "classesStart": ["Ranger"]},
    "sm": {"id": "sm", "name": "Small", "stats": ["2% increased Life"]},
    "sm2": {"id": "sm2", "name": "Small", "stats": ["3% increased Life"]}
  }
}"#;

const STAT_TREE: &str = r#"{
  "version": "stats_1",
  "nodes": {
    "a": {"id": "a", "name": "A", "stats": ["10% increased Life"]},
    "b": {"id": "b", "name": "B", "stats": ["20% increased Life"]},
    "c": {"id": "c", "name": "C", "stats": ["+5 to Strength"]},
    "d": {"id": "d", "name": "D", "stats": ["Adds 1 to 10 Fire Damage"]},
    "e": {"id": "e", "name": "E", "stats": ["Adds 1 to 10 Fire Damage"]},
    "f": {"id": "f", "name": "F", "stats": ["5 to 10 Damage"]},
    "g": {"id": "g", "name": "G", "stats": ["-3 to Dexterity"]},
    "h": {"id": "h", "name": "H", "stats": ["0.5% increased Speed"]},
    "i": {"id": "i", "name": "I", "stats": ["0.25% increased Speed"]},
    "j": {"id": "j", "name": "J", "stats": ["+0 to Armour"]},
    "attr": {"id": "attr", "name": "Attr", "stats": ["+5 to any Attribute"]},
    "attr2": {"id": "attr2", "name": "Attr 2", "stats": ["+5 to any Attribute"]}
  }
}"#;

fn ranger_with_first_notable() -> (Vec<String>, String, String) {
    let tree = tree();
    let start = tree
        .class_start_id("ranger")
        .expect("ranger start")
        .to_string();
    let nearby = nearby_nodes(tree.find_nearby_notables(
        "Ranger",
        &NearbyOptions {
            max_distance: 12,
            limit: 8,
            ..NearbyOptions::default()
        },
    ));
    let first = tree
        .resolve_node_id_filtered(&nearby.nearby_nodes[0].name, true, Some(&start))
        .expect("first notable resolves");
    let sources = BTreeSet::from([start.clone()]);
    let allocated = tree
        .shortest_path_from_set(&sources, &first)
        .expect("path to first notable");
    let names: Vec<String> = nearby
        .nearby_nodes
        .iter()
        .skip(1)
        .filter(|candidate| {
            match tree.resolve_node_id_filtered(&candidate.name, true, Some(&start)) {
                Some(id) => !allocated.contains(&id),
                None => false,
            }
        })
        .map(|candidate| candidate.name.clone())
        .collect();
    assert!(names.len() >= 2, "two further notables near Ranger");
    (allocated, names[0].clone(), names[1].clone())
}

#[test]
fn tree_loads_with_keystones_and_edges() {
    let tree = tree();
    assert_eq!(tree.version(), "1_0");
    assert!(tree.nodes().len() > 4000);
    assert_eq!(tree.classes().len(), 10);
    assert!(tree.class_start_id("ranger").is_some());
    assert!(tree.class_start_id("monk").is_some());
    assert!(tree.class_start_id(" Ranger ").is_some());
    assert!(tree.class_start_id("no such class").is_none());
    let ranger_start = tree.class_start_id("ranger").expect("ranger start");
    assert!(tree.node(ranger_start).is_some());
    assert!(tree.node("no such node").is_none());
}

#[test]
fn search_keystones_and_stats_with_distance() {
    let tree = tree();
    let result = tree.search_nodes(&SearchOptions {
        node_type: "keystone",
        class_origin: Some("Ranger"),
        limit: 10,
        ..SearchOptions::default()
    });
    assert!(result.total_matches >= 30);
    assert_eq!(result.results.len(), 10);
    let first = &result.results[0];
    assert_eq!(first.node_type, "keystone");
    assert!(!first.stats.is_empty());
    assert!(first.points_from_start.is_some_and(|points| points > 0));
    assert_eq!(result.class_origin.as_deref(), Some("Ranger"));
    assert_eq!(result.node_type, "keystone");
}

#[test]
fn search_deadeye_ascendancy() {
    let tree = tree();
    let result = tree.search_nodes(&SearchOptions {
        ascendancy: Some("Deadeye"),
        limit: 15,
        ..SearchOptions::default()
    });
    assert!(result.total_matches > 0);
    assert!(
        result
            .results
            .iter()
            .all(|entry| entry.ascendancy.as_deref() == Some("Deadeye"))
    );
    assert!(result.results.iter().any(|entry| !entry.stats.is_empty()));
}

#[test]
fn search_defaults_limits_and_unknown_types() {
    let tree = tree();
    let default = tree.search_nodes(&SearchOptions::default());
    assert_eq!(default.results.len(), 12);
    assert!(default.total_matches > 12);
    assert_eq!(default.node_type, "all");
    assert_eq!(default.results[0].node_type, "keystone");

    let one = tree.search_nodes(&SearchOptions {
        limit: 0,
        ..SearchOptions::default()
    });
    assert_eq!(one.results.len(), 1);
    let max = tree.search_nodes(&SearchOptions {
        limit: 999,
        ..SearchOptions::default()
    });
    assert_eq!(max.results.len(), 25);

    let without = tree.search_nodes(&SearchOptions {
        limit: 5,
        ..SearchOptions::default()
    });
    let empty_ascendancy = tree.search_nodes(&SearchOptions {
        ascendancy: Some(""),
        limit: 5,
        ..SearchOptions::default()
    });
    assert_eq!(result_ids(&without), result_ids(&empty_ascendancy));
    let empty_origin = tree.search_nodes(&SearchOptions {
        class_origin: Some(""),
        limit: 5,
        ..SearchOptions::default()
    });
    assert!(
        empty_origin
            .results
            .iter()
            .all(|entry| entry.points_from_start.is_none())
    );
    let unknown_type = tree.search_nodes(&SearchOptions {
        node_type: "bogus",
        limit: 25,
        ..SearchOptions::default()
    });
    assert!(unknown_type.total_matches >= without.total_matches);
    let small = tree.search_nodes(&SearchOptions {
        node_type: "small",
        limit: 25,
        ..SearchOptions::default()
    });
    assert!(small.results.iter().all(|entry| entry.node_type == "small"));
}

#[test]
fn search_unknown_origin_still_returns_results() {
    let tree = tree();
    let result = tree.search_nodes(&SearchOptions {
        class_origin: Some("No Such Class Xyz"),
        limit: 5,
        ..SearchOptions::default()
    });
    assert_eq!(result.results.len(), 5);
    assert!(
        result
            .results
            .iter()
            .all(|entry| entry.points_from_start.is_none())
    );
}

#[test]
fn plan_passive_path_computes_exact_points_and_stats() {
    let tree = tree();
    let nearby = nearby_nodes(tree.find_nearby_notables(
        "Ranger",
        &NearbyOptions {
            max_distance: 10,
            limit: 5,
            ..NearbyOptions::default()
        },
    ));
    assert!(nearby.count >= 2);
    let first = nearby.nearby_nodes[0].name.clone();
    let second = nearby.nearby_nodes[1].name.clone();
    let plan = planned_path(tree.plan_path("Ranger", &[first, second]));
    assert!(plan.total_passive_points > 0);
    assert_eq!(plan.targets_reached.len(), 2);
    assert!(!plan.route.aggregated_stats.is_empty());
}

#[test]
fn plan_path_from_a_class_also_lists_the_ordered_path() {
    let (_, target, _) = ranger_with_first_notable();
    let plan = planned_path(tree().plan_path("Ranger", std::slice::from_ref(&target)));
    assert_eq!(plan.path.len(), plan.total_passive_points);
    assert_eq!(
        plan.path.last().map(|step| step.name.as_str()),
        Some(target.as_str())
    );
}

#[test]
fn plan_from_allocated_returns_ordered_new_nodes() {
    let tree = tree();
    let (allocated, target, _) = ranger_with_first_notable();
    let plan =
        planned_allocated(tree.plan_from_allocated(&allocated, std::slice::from_ref(&target)));
    assert_eq!(plan.new_points, plan.path.len());
    assert!(plan.new_points > 0);
    assert_eq!(
        plan.path.last().map(|step| step.name.as_str()),
        Some(target.as_str())
    );
    let mut taken: BTreeSet<String> = allocated.iter().cloned().collect();
    for step in &plan.path {
        assert!(!taken.contains(&step.id));
        let node = tree.node(&step.id).expect("path node exists");
        assert!(
            node.neighbors
                .iter()
                .any(|neighbor| taken.contains(neighbor))
        );
        taken.insert(step.id.clone());
    }
    for step in &plan.path {
        let node = tree.node(&step.id).expect("path node exists");
        assert!(node.ascendancy().is_none());
    }
    let from_class = planned_path(tree.plan_path("Ranger", &[target]));
    assert!(plan.new_points <= from_class.total_passive_points);
    assert_eq!(plan.targets_reached[0].additional_points, plan.new_points);
}

#[test]
fn plan_from_allocated_handles_two_targets_allocated_targets_and_bad_input() {
    let tree = tree();
    let (allocated, first, second) = ranger_with_first_notable();
    let both = planned_allocated(tree.plan_from_allocated(&allocated, &[first.clone(), second]));
    assert!(!both.targets_reached.is_empty());
    assert_eq!(both.targets_reached.len(), 2);
    let additional: usize = both
        .targets_reached
        .iter()
        .map(|step| step.additional_points)
        .sum();
    assert_eq!(additional, both.new_points);
    let unique: BTreeSet<&str> = both.path.iter().map(|step| step.id.as_str()).collect();
    assert_eq!(unique.len(), both.new_points);

    let owned = tree
        .node(allocated.last().expect("allocated is not empty"))
        .expect("owned node exists")
        .name
        .clone();
    let again = planned_allocated(tree.plan_from_allocated(&allocated, &[owned]));
    assert_eq!(again.new_points, 0);
    assert!(again.path.is_empty());
    assert_eq!(again.targets_reached[0].already_allocated, Some(true));

    let ascendancy_id = tree
        .nodes()
        .iter()
        .find(|node| node.ascendancy() == Some("Deadeye"))
        .map(|node| node.id.clone())
        .expect("Deadeye node exists");
    let base =
        planned_allocated(tree.plan_from_allocated(&allocated, std::slice::from_ref(&first)))
            .new_points;
    let mut extended = allocated.clone();
    extended.push(ascendancy_id);
    extended.push("999999999".to_string());
    let with_extra =
        planned_allocated(tree.plan_from_allocated(&extended, std::slice::from_ref(&first)))
            .new_points;
    assert_eq!(base, with_extra);

    let error = allocated_error(tree.plan_from_allocated(&["999999999".to_string()], &[first]));
    assert!(error.contains("main-tree"));
    let error =
        allocated_error(tree.plan_from_allocated(&allocated, &["No Such Node Xyz".to_string()]));
    assert!(error.contains("None of the target nodes"));
}

#[test]
fn plan_errors_for_bad_start_empty_targets_and_unknown_targets() {
    let tree = tree();
    let error = plan_path_error(tree.plan_path("No Such Class Xyz", &["Blur".to_string()]));
    assert!(error.contains("Could not resolve starting class or node"));
    let error = plan_path_error(tree.plan_path("Ranger", &[]));
    assert!(error.contains("Provide at least one target"));
    let error = plan_path_error(tree.plan_path("Ranger", &["No Such Node Xyz".to_string()]));
    assert!(error.contains("None of the target nodes"));
}

#[test]
fn plan_target_cap_and_numeric_ids() {
    let tree = tree();
    let (allocated, target, _) = ranger_with_first_notable();
    let mut targets: Vec<String> = tree
        .nodes()
        .iter()
        .filter(|node| node.is_notable && node.ascendancy().is_none())
        .take(8)
        .map(|node| node.id.clone())
        .collect();
    assert_eq!(targets.len(), 8);
    targets.push("No Such Node Xyz".to_string());
    let capped = planned_allocated(tree.plan_from_allocated(&allocated, &targets));
    assert!(
        !capped
            .not_found
            .iter()
            .any(|name| name == "No Such Node Xyz")
    );

    let by_name = planned_allocated(tree.plan_from_allocated(&allocated, &[target]));
    let resolved_id = by_name.path.last().expect("target is reached").id.clone();
    let by_id = planned_allocated(tree.plan_from_allocated(&allocated, &[resolved_id]));
    assert_eq!(by_id.new_points, by_name.new_points);
}

#[test]
fn nearby_unallocated_measures_from_the_allocated_set() {
    let tree = tree();
    let (allocated, target, _) = ranger_with_first_notable();
    let owned = tree
        .node(allocated.last().expect("allocated is not empty"))
        .expect("owned node exists")
        .name
        .clone();
    let nearby = nearby_nodes(tree.find_nearby_unallocated(
        &allocated,
        &NearbyOptions {
            max_distance: 12,
            limit: 25,
            ..NearbyOptions::default()
        },
    ));
    assert!(!nearby.nearby_nodes.iter().any(|node| node.name == owned));
    assert!(nearby.nearby_nodes.iter().any(|node| node.name == target));
    let hit = nearby
        .nearby_nodes
        .iter()
        .find(|node| node.name == target)
        .expect("target is nearby");
    let plan = planned_allocated(tree.plan_from_allocated(&allocated, &[target]));
    assert_eq!(hit.distance_points, plan.new_points);
    let distances: Vec<usize> = nearby
        .nearby_nodes
        .iter()
        .map(|node| node.distance_points)
        .collect();
    let mut sorted = distances.clone();
    sorted.sort_unstable();
    assert_eq!(distances, sorted);

    let error = nearby_error(tree.find_nearby_unallocated(
        &[],
        &NearbyOptions {
            max_distance: 5,
            ..NearbyOptions::default()
        },
    ));
    assert!(error.contains("main-tree"));
}

#[test]
fn nearby_notables_rejects_an_unknown_anchor_and_clamps_options() {
    let tree = tree();
    let error =
        nearby_error(tree.find_nearby_notables("No Such Anchor Xyz", &NearbyOptions::default()));
    assert!(error.contains("Could not resolve anchor"));
    let clamped = nearby_nodes(tree.find_nearby_notables(
        "Ranger",
        &NearbyOptions {
            max_distance: 0,
            limit: 0,
            stat_filter: None,
        },
    ));
    assert_eq!(clamped.max_distance, 1);
    assert!(clamped.nearby_nodes.len() <= 1);
    let limited = nearby_nodes(tree.find_nearby_notables(
        "Ranger",
        &NearbyOptions {
            max_distance: 12,
            limit: 0,
            stat_filter: None,
        },
    ));
    assert!(limited.count > 1);
    assert_eq!(limited.nearby_nodes.len(), 1);
    let filtered = nearby_nodes(tree.find_nearby_notables(
        "Ranger",
        &NearbyOptions {
            max_distance: 12,
            stat_filter: Some("movement speed"),
            limit: 5,
        },
    ));
    assert!(filtered.nearby_nodes.iter().all(|node| {
        let haystack = format!(
            "{} {}",
            node.name.to_lowercase(),
            node.stats.join(" ").to_lowercase()
        );
        haystack.contains("movement") && haystack.contains("speed")
    }));
}

#[test]
fn header_counts_points_spent_not_start_nodes() {
    let tree = tree();
    let (allocated, _, _) = ranger_with_first_notable();
    let ascendancy_start = tree
        .nodes()
        .iter()
        .find(|node| node.is_ascendancy_start && node.ascendancy() == Some("Deadeye"))
        .map(|node| node.id.clone())
        .expect("Deadeye start exists");
    let ascendancy_node = tree
        .nodes()
        .iter()
        .find(|node| {
            node.ascendancy() == Some("Deadeye")
                && !node.stats.is_empty()
                && !node.is_ascendancy_start
        })
        .map(|node| node.id.clone())
        .expect("Deadeye passive exists");
    let mut selected = allocated.clone();
    selected.push(ascendancy_start);
    selected.push(ascendancy_node);
    let summary = tree.summarize_allocated(&selected, None);
    assert_eq!(summary.passive_points, allocated.len() - 1);
    assert_eq!(summary.ascendancy_points, 1);
    assert_eq!(summary.total, allocated.len() + 2);
}

#[test]
fn summary_classifies_nodes_and_counts_duplicates_once() {
    let tree = PassiveTree::from_json_str(SUMMARY_TREE).expect("summary tree parses");
    let selected = vec![
        "k".to_string(),
        "n".to_string(),
        "as".to_string(),
        "a".to_string(),
        "j".to_string(),
        "s".to_string(),
        "sm".to_string(),
        "sm2".to_string(),
        "sm".to_string(),
        "zzz".to_string(),
        "zzz".to_string(),
    ];
    let summary = tree.summarize_allocated(&selected, None);
    assert_eq!(summary.total, 9);
    assert_eq!(summary.passive_points, 5);
    assert_eq!(summary.ascendancy_points, 1);
    assert_eq!(summary.ascendancy.len(), 1);
    assert_eq!(summary.ascendancy[0].ascendancy.as_deref(), Some("Deadeye"));
    assert_eq!(summary.keystones.len(), 1);
    assert_eq!(summary.keystones[0].ascendancy, None);
    assert_eq!(summary.notables.len(), 1);
    assert_eq!(summary.jewel_sockets, 1);
    assert_eq!(summary.unknown, 1);
    assert_eq!(
        summary.small,
        vec![poa_core::passive_tree::SmallCount {
            name: "Small".to_string(),
            count: 2,
        }]
    );
    assert_eq!(summary.small_totals, vec!["5% increased Life"]);
    assert_eq!(
        summary.totals,
        vec!["6% increased Life", "5% increased Mana"]
    );
}

#[test]
fn summary_of_an_empty_selection_is_empty() {
    let summary = tree().summarize_allocated(&[], None);
    assert_eq!(summary.total, 0);
    assert_eq!(summary.passive_points, 0);
    assert_eq!(summary.ascendancy_points, 0);
    assert_eq!(summary.unknown, 0);
    assert!(summary.small.is_empty());
    assert!(summary.totals.is_empty());
    assert!(summary.small_totals.is_empty());
}

#[test]
fn attribute_overrides_replace_any_attribute() {
    let tree = tree();
    let attribute = tree
        .nodes()
        .iter()
        .find(|node| node.node_type() == "small" && node.stats == ["+5 to any Attribute"])
        .map(|node| node.id.clone())
        .expect("attribute node exists");
    let socket = tree
        .nodes()
        .iter()
        .find(|node| node.node_type() == "jewel_socket")
        .map(|node| node.id.clone())
        .expect("jewel socket exists");
    let overrides = BTreeMap::from([("dex".to_string(), vec![attribute.clone()])]);
    let summary = tree.summarize_allocated(
        &[attribute.clone(), socket, "999999999".to_string()],
        Some(&overrides),
    );
    assert_eq!(summary.total, 3);
    assert_eq!(summary.unknown, 1);
    assert_eq!(summary.jewel_sockets, 1);
    assert!(
        summary
            .small_totals
            .iter()
            .any(|line| line.contains("Dexterity"))
    );
    assert!(
        !summary
            .small_totals
            .iter()
            .any(|line| line.contains("any Attribute"))
    );
    let plain = tree.summarize_allocated(&[attribute], None);
    assert_eq!(plain.total, 1);
    assert!(
        plain
            .small_totals
            .iter()
            .any(|line| line.contains("any Attribute"))
    );
}

#[test]
fn aggregate_stats_groups_numbers_and_keeps_text_lines() {
    let tree = PassiveTree::from_json_str(STAT_TREE).expect("stat tree parses");
    let selected: Vec<String> = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]
        .iter()
        .map(|id| id.to_string())
        .collect();
    let summary = tree.summarize_allocated(&selected, None);
    assert_eq!(summary.passive_points, 10);
    assert_eq!(
        summary.small_totals,
        vec![
            "30% increased Life",
            "+5 to Strength",
            "-3 to Dexterity",
            "0.75% increased Speed",
            "0 to Armour",
            "Adds 1 to 10 Fire Damage",
            "5 to 10 Damage",
        ]
    );
    let overrides = BTreeMap::from([
        ("dex".to_string(), vec!["attr".to_string()]),
        ("str".to_string(), vec!["attr2".to_string()]),
    ]);
    let plain = tree.summarize_allocated(&["attr".to_string(), "attr2".to_string()], None);
    assert_eq!(plain.small_totals, vec!["+10 to any Attribute"]);
    let chosen =
        tree.summarize_allocated(&["attr".to_string(), "attr2".to_string()], Some(&overrides));
    assert_eq!(
        chosen.small_totals,
        vec!["+5 to Dexterity", "+5 to Strength"]
    );
}

#[test]
fn shortest_path_validates_sources_and_is_deterministic() {
    let tree = tree();
    let unknown = BTreeSet::from(["999999999".to_string()]);
    assert_eq!(
        tree.shortest_path_from_set(&unknown, "999999999"),
        Some(vec!["999999999".to_string()])
    );
    assert_eq!(tree.shortest_path_from_set(&unknown, "4"), None);

    let start = tree
        .class_start_id("ranger")
        .expect("ranger start")
        .to_string();
    let sources = BTreeSet::from([start.clone()]);
    assert_eq!(
        tree.shortest_path_from_set(&sources, &start),
        Some(vec![start.clone()])
    );
    let target = nearby_nodes(tree.find_nearby_notables(
        "Ranger",
        &NearbyOptions {
            max_distance: 12,
            limit: 1,
            ..NearbyOptions::default()
        },
    ))
    .nearby_nodes[0]
        .name
        .clone();
    let target_id = tree
        .resolve_node_id_filtered(&target, true, Some(&start))
        .expect("target resolves");
    let path = tree
        .shortest_path_from_set(&sources, &target_id)
        .expect("target is reachable");
    assert_eq!(path.first(), Some(&start));
    assert_eq!(path.last(), Some(&target_id));
    assert!(path.iter().all(|id| {
        tree.node(id)
            .expect("path node exists")
            .ascendancy()
            .is_none()
    }));
    let again = tree
        .shortest_path_from_set(&sources, &target_id)
        .expect("target is reachable");
    assert_eq!(path, again);
}

#[test]
fn layout_export_skips_and_dedupes_with_real_data() {
    let tree = tree();
    let layout = tree.layout();
    assert_eq!(layout.version, tree.version());
    let expected = tree
        .nodes()
        .iter()
        .filter(|node| {
            !node.is_only_image
                && node.ascendancy().is_none()
                && node.x.is_some()
                && node.y.is_some()
        })
        .count();
    assert_eq!(layout.nodes.len(), expected);
    assert!(layout.nodes.len() > 4000);
    let ids: BTreeSet<&str> = layout.nodes.iter().map(|node| node.id.as_str()).collect();
    for node in &layout.nodes {
        let data = tree.node(&node.id).expect("layout id exists");
        assert!(data.ascendancy().is_none());
        assert!(!data.is_only_image);
        assert!(node.x.is_finite());
        assert!(node.y.is_finite());
        assert!(node.stats.len() <= 4);
        assert!(
            ["keystone", "notable", "jewel", "start", "small"].contains(&node.node_type.as_str())
        );
    }
    let unique: BTreeSet<(&str, &str)> = layout
        .edges
        .iter()
        .map(|[left, right]| (left.as_str(), right.as_str()))
        .collect();
    assert_eq!(unique.len(), layout.edges.len());
    for [left, right] in &layout.edges {
        assert!(left <= right);
        assert!(ids.contains(left.as_str()));
        assert!(ids.contains(right.as_str()));
        let left_node = tree.node(left).expect("edge endpoint exists");
        let right_node = tree.node(right).expect("edge endpoint exists");
        assert!(left_node.neighbors.contains(right) || right_node.neighbors.contains(left));
    }
}

#[test]
fn mini_tree_parses_defaults_and_exports_layout() {
    let tree = PassiveTree::from_json_str(MINI_TREE).expect("mini tree parses");
    assert_eq!(tree.version(), "test_1");
    assert_eq!(tree.nodes().len(), 8);
    assert_eq!(tree.class_start_id("ranger"), Some("8"));
    let plain = tree.node("5").expect("node 5 exists");
    assert_eq!(plain.x, None);
    assert_eq!(plain.y, None);
    assert!(plain.stats.is_empty());
    assert_eq!(plain.node_type(), "small");
    assert_eq!(
        tree.node("3").expect("node 3 exists").node_type(),
        "ascendancy"
    );
    assert_eq!(
        tree.node("6").expect("node 6 exists").node_type(),
        "keystone"
    );
    assert_eq!(
        tree.node("7").expect("node 7 exists").node_type(),
        "jewel_socket"
    );
    assert_eq!(
        tree.node("8").expect("node 8 exists").node_type(),
        "class_start"
    );

    let layout = tree.layout();
    let ids: Vec<&str> = layout.nodes.iter().map(|node| node.id.as_str()).collect();
    assert_eq!(ids, vec!["1", "2", "6", "7", "8"]);
    let types: Vec<&str> = layout
        .nodes
        .iter()
        .map(|node| node.node_type.as_str())
        .collect();
    assert_eq!(
        types,
        vec!["small", "notable", "keystone", "jewel", "start"]
    );
    assert_eq!(layout.nodes[2].stats, vec!["1", "2", "3", "4"]);
    let edges: Vec<(String, String)> = layout
        .edges
        .iter()
        .map(|[left, right]| (left.clone(), right.clone()))
        .collect();
    assert_eq!(
        edges,
        vec![
            ("1".to_string(), "2".to_string()),
            ("1".to_string(), "6".to_string()),
            ("2".to_string(), "7".to_string()),
            ("2".to_string(), "8".to_string()),
        ]
    );
}

#[test]
fn mini_tree_resolves_starts_and_names() {
    let tree = PassiveTree::from_json_str(MINI_TREE).expect("mini tree parses");
    let (id, label) = tree.resolve_start_id("Deadeye");
    assert_eq!(id.as_deref(), Some("8"));
    assert_eq!(label, "Class Start (Ranger / Deadeye)");
    let (id, label) = tree.resolve_start_id("Ranger");
    assert_eq!(id.as_deref(), Some("8"));
    assert_eq!(label, "Class Start (Ranger)");
    let (id, label) = tree.resolve_start_id("Small");
    assert_eq!(id.as_deref(), Some("1"));
    assert_eq!(label, "Small");
    let (id, label) = tree.resolve_start_id("No Such Thing");
    assert_eq!(id, None);
    assert_eq!(label, "No Such Thing");
    assert_eq!(tree.resolve_node_id("notable").as_deref(), Some("2"));
    assert_eq!(
        tree.resolve_node_id_filtered("ascendancy", false, None)
            .as_deref(),
        Some("3")
    );
    assert_eq!(tree.resolve_node_id("ascendancy"), None);
}

#[test]
fn invalid_json_is_rejected() {
    assert!(PassiveTree::from_json_str("").is_err());
    assert!(PassiveTree::from_json_str("not json").is_err());
    assert!(PassiveTree::from_json_str("[]").is_err());
    assert!(PassiveTree::from_json_str(r#"{"nodes": {"1": {"x": "bad"}}}"#).is_err());
    let empty = PassiveTree::from_json_str(r#"{"nodes": {}}"#).expect("empty tree parses");
    assert_eq!(empty.version(), "unknown");
    assert!(empty.nodes().is_empty());
    assert!(empty.layout().nodes.is_empty());
    assert!(empty.layout().edges.is_empty());
}
