//! Port of backend/app/passive_tree.py.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

const BUNDLED_TREE_JSON: &[u8] = include_bytes!("../../../assets/data/tree.json");
const UNREACHABLE_DISTANCE: usize = 9999;
const SEARCH_LIMIT_MAX: usize = 25;
const NEARBY_DISTANCE_MAX: usize = 20;
const TARGETS_MAX: usize = 8;
const LAYOUT_STATS_MAX: usize = 4;

/// Failure to read the passive tree JSON.
#[derive(Debug)]
pub struct TreeError {
    source: serde_json::Error,
}

impl fmt::Display for TreeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid passive tree JSON: {}", self.source)
    }
}

impl std::error::Error for TreeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

impl From<serde_json::Error> for TreeError {
    fn from(source: serde_json::Error) -> Self {
        Self { source }
    }
}

/// One node of the passive tree, as stored in `tree.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeNode {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub stats: Vec<String>,
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
    #[serde(default)]
    pub is_keystone: bool,
    #[serde(default)]
    pub is_notable: bool,
    #[serde(default)]
    pub is_jewel_socket: bool,
    #[serde(default)]
    pub is_ascendancy_start: bool,
    #[serde(default)]
    pub ascendancy_name: Option<String>,
    #[serde(default)]
    pub class_start_index: Option<i64>,
    #[serde(default)]
    pub classes_start: Vec<String>,
    #[serde(default)]
    pub is_only_image: bool,
    #[serde(default)]
    pub is_multiple_choice: bool,
    #[serde(default)]
    pub is_multiple_choice_option: bool,
    #[serde(default)]
    pub reminder_text: Vec<String>,
    #[serde(default)]
    pub neighbors: Vec<String>,
}

impl TreeNode {
    /// The engine's kind for this node: ascendancy, keystone, notable, jewel_socket,
    /// class_start, or small.
    pub fn node_type(&self) -> &'static str {
        if self.ascendancy().is_some() {
            return "ascendancy";
        }
        if self.is_keystone {
            return "keystone";
        }
        if self.is_notable {
            return "notable";
        }
        if self.is_jewel_socket {
            return "jewel_socket";
        }
        if !self.classes_start.is_empty() {
            return "class_start";
        }
        "small"
    }

    /// The ascendancy name, treating an empty string as absent.
    pub fn ascendancy(&self) -> Option<&str> {
        self.ascendancy_name
            .as_deref()
            .filter(|name| !name.is_empty())
    }
}

/// One class row of `tree.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeClass {
    #[serde(default)]
    pub index: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ascendancies: Vec<String>,
}

#[derive(Deserialize)]
struct RawTree {
    version: Option<String>,
    #[serde(default)]
    classes: Vec<TreeClass>,
    #[serde(default)]
    nodes: serde_json::Map<String, serde_json::Value>,
}

/// Options for [`PassiveTree::search_nodes`].
#[derive(Debug, Clone)]
pub struct SearchOptions<'a> {
    pub query: Option<&'a str>,
    pub node_type: &'a str,
    pub class_origin: Option<&'a str>,
    pub ascendancy: Option<&'a str>,
    pub limit: usize,
}

impl Default for SearchOptions<'_> {
    fn default() -> Self {
        Self {
            query: None,
            node_type: "all",
            class_origin: None,
            ascendancy: None,
            limit: 12,
        }
    }
}

/// Options for the nearby-node searches.
#[derive(Debug, Clone)]
pub struct NearbyOptions<'a> {
    pub max_distance: usize,
    pub stat_filter: Option<&'a str>,
    pub limit: usize,
}

impl Default for NearbyOptions<'_> {
    fn default() -> Self {
        Self {
            max_distance: 6,
            stat_filter: None,
            limit: 12,
        }
    }
}

/// One scored node of a tree search.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TreeSearchEntry {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub node_type: String,
    pub stats: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ascendancy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points_from_start: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminder: Option<Vec<String>>,
}

/// Result of [`PassiveTree::search_nodes`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TreeSearchResult {
    pub tree_version: String,
    pub query: Option<String>,
    pub node_type: String,
    pub class_origin: Option<String>,
    pub ascendancy: Option<String>,
    pub total_matches: usize,
    pub results: Vec<TreeSearchEntry>,
}

/// One node of a planned allocation route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedNode {
    pub order: usize,
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub node_type: String,
    pub stats: Vec<String>,
}

/// One reached target of a planned route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TargetStep {
    pub target: String,
    #[serde(rename = "type")]
    pub node_type: String,
    pub additional_points: usize,
    pub stats: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub already_allocated: Option<bool>,
}

/// A keystone or notable crossed by a route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotableOnPath {
    pub name: String,
    #[serde(rename = "type")]
    pub node_type: String,
    pub stats: Vec<String>,
}

/// Stats and highlights of a route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteStats {
    pub notables_and_keystones_on_path: Vec<NotableOnPath>,
    pub jewel_sockets_on_path: usize,
    pub aggregated_stats: Vec<String>,
}

/// The `error` object the original returns for bad plan input.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorOutput {
    pub error: String,
}

/// Result of [`PassiveTree::plan_path`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PlanPathResult {
    Error(ErrorOutput),
    Planned(PathPlan),
}

/// A successful class-or-node to targets plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathPlan {
    pub tree_version: String,
    pub start: String,
    pub total_passive_points: usize,
    pub path: Vec<PlannedNode>,
    pub targets_reached: Vec<TargetStep>,
    pub not_found: Vec<String>,
    #[serde(flatten)]
    pub route: RouteStats,
}

/// Result of [`PassiveTree::plan_from_allocated`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PlanFromAllocatedResult {
    Error(ErrorOutput),
    Planned(AllocatedPlan),
}

/// A successful allocated-tree to targets plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AllocatedPlan {
    pub tree_version: String,
    pub start: String,
    pub new_points: usize,
    pub path: Vec<PlannedNode>,
    pub targets_reached: Vec<TargetStep>,
    pub not_found: Vec<String>,
    #[serde(flatten)]
    pub route: RouteStats,
}

/// One nearby unallocated node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NearbyNode {
    pub name: String,
    #[serde(rename = "type")]
    pub node_type: String,
    pub distance_points: usize,
    pub stats: Vec<String>,
}

/// A successful nearby search.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NearbyNodes {
    pub tree_version: String,
    pub anchor: String,
    pub max_distance: usize,
    pub stat_filter: Option<String>,
    pub count: usize,
    pub nearby_nodes: Vec<NearbyNode>,
}

/// Result of the nearby searches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum NearbyResult {
    Error(ErrorOutput),
    Nearby(NearbyNodes),
}

/// A named node in an allocated summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NamedNode {
    pub id: String,
    pub name: String,
    pub stats: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ascendancy: Option<String>,
}

/// A repeated small passive and its count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmallCount {
    pub name: String,
    pub count: usize,
}

/// Result of [`PassiveTree::summarize_allocated`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AllocatedSummary {
    pub total: usize,
    pub passive_points: usize,
    pub ascendancy_points: usize,
    pub ascendancy: Vec<NamedNode>,
    pub keystones: Vec<NamedNode>,
    pub notables: Vec<NamedNode>,
    pub small: Vec<SmallCount>,
    pub small_totals: Vec<String>,
    pub totals: Vec<String>,
    pub jewel_sockets: usize,
    pub unknown: usize,
}

/// One compact layout node for the tree canvas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutNode {
    pub id: String,
    pub x: f64,
    pub y: f64,
    #[serde(rename = "t")]
    pub node_type: String,
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "s")]
    pub stats: Vec<String>,
}

/// Compact layout export for `/api/passive-tree/layout`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TreeLayout {
    pub version: String,
    pub nodes: Vec<LayoutNode>,
    pub edges: Vec<[String; 2]>,
}

/// Deterministic PoE 2 passive tree search, path planning, and stat aggregation.
#[derive(Debug, Clone)]
pub struct PassiveTree {
    version: String,
    classes: Vec<TreeClass>,
    nodes: Vec<TreeNode>,
    node_index: HashMap<String, usize>,
    class_start_ids: BTreeMap<String, String>,
    ascendancy_to_class: HashMap<String, String>,
    names: NameIndex,
}

impl PassiveTree {
    /// Load the tree bundled in `assets/data/tree.json`.
    pub fn load_bundled() -> Result<Self, TreeError> {
        Self::from_json_bytes(BUNDLED_TREE_JSON)
    }

    /// Build the engine from UTF-8 JSON text.
    pub fn from_json_str(text: &str) -> Result<Self, TreeError> {
        Self::from_json_bytes(text.as_bytes())
    }

    /// Build the engine from JSON bytes.
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, TreeError> {
        let raw: RawTree = serde_json::from_slice(bytes)?;
        let RawTree {
            version,
            classes,
            nodes: raw_nodes,
        } = raw;
        let version = version.unwrap_or_else(|| "unknown".to_string());
        let node_capacity = raw_nodes.len();
        let mut nodes = Vec::with_capacity(node_capacity);
        let mut node_index = HashMap::with_capacity(node_capacity);
        for (id, value) in raw_nodes {
            let mut node: TreeNode = serde_json::from_value(value)?;
            // The object key is the id every lookup uses; the nested id field repeats it.
            node.id = id.clone();
            let index = nodes.len();
            node_index.insert(id, index);
            nodes.push(node);
        }
        let class_start_ids = build_class_start_ids(&nodes);
        let ascendancy_to_class = build_ascendancy_to_class(&classes);
        let names = build_name_index(&nodes);
        debug_assert_eq!(node_index.len(), nodes.len());
        debug_assert!(node_index.values().all(|&index| index < nodes.len()));
        Ok(Self {
            version,
            classes,
            nodes,
            node_index,
            class_start_ids,
            ascendancy_to_class,
            names,
        })
    }

    /// The tree data version, such as `1_0`.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The class rows of the tree data.
    pub fn classes(&self) -> &[TreeClass] {
        &self.classes
    }

    /// Every node in file order.
    pub fn nodes(&self) -> &[TreeNode] {
        &self.nodes
    }

    /// Look one node up by id.
    pub fn node(&self, id: &str) -> Option<&TreeNode> {
        let index = *self.node_index.get(id)?;
        debug_assert!(index < self.nodes.len());
        self.nodes.get(index)
    }

    /// The class start node id for a class name, case-insensitive.
    pub fn class_start_id(&self, class: &str) -> Option<&str> {
        let key = class.trim().to_lowercase();
        self.class_start_ids.get(&key).map(String::as_str)
    }

    /// Resolve a class name, ascendancy name, or node name to a main-tree start id.
    pub fn resolve_start_id(&self, start_name: &str) -> (Option<String>, String) {
        let key = start_name.trim().to_lowercase();
        if let Some(id) = self.class_start_ids.get(&key) {
            debug_assert!(self.node(id).is_some());
            return (
                Some(id.clone()),
                format!("Class Start ({})", title_case(start_name)),
            );
        }
        if let Some(base_class) = self.ascendancy_to_class.get(&key)
            && let Some(id) = self.class_start_ids.get(base_class)
        {
            let label = format!(
                "Class Start ({} / {})",
                title_case(base_class),
                title_case(start_name)
            );
            return (Some(id.clone()), label);
        }
        if let Some(id) = self.resolve_node_id(start_name) {
            let label = self
                .node(&id)
                .map_or_else(|| id.clone(), |node| node.name.clone());
            return (Some(id), label);
        }
        (None, start_name.to_string())
    }

    /// Resolve a node name on the main tree, without a nearby preference.
    pub fn resolve_node_id(&self, query: &str) -> Option<String> {
        self.resolve_node_id_filtered(query, true, None)
    }

    /// Resolve a node name, optionally keeping only main-tree nodes and preferring
    /// the copy nearest an anchor.
    pub fn resolve_node_id_filtered(
        &self,
        query: &str,
        main_tree_only: bool,
        prefer_near: Option<&str>,
    ) -> Option<String> {
        let filtered = self.candidate_ids(query, main_tree_only);
        if filtered.len() <= 1 {
            return filtered.into_iter().next();
        }
        let distances = prefer_near.and_then(|anchor| self.distances_from(anchor));
        nearest_candidate(filtered, distances.as_ref())
    }

    /// The shortest path from any source to a target, or `None` when unreachable.
    pub fn shortest_path_from_set(
        &self,
        sources: &BTreeSet<String>,
        target_id: &str,
    ) -> Option<Vec<String>> {
        if sources.contains(target_id) {
            return Some(vec![target_id.to_string()]);
        }
        let mut parent: HashMap<String, Option<String>> = HashMap::with_capacity(self.nodes.len());
        let mut queue: VecDeque<String> = VecDeque::with_capacity(sources.len());
        for source in sources {
            if self.node(source).is_none() {
                continue;
            }
            if parent.contains_key(source) {
                continue;
            }
            parent.insert(source.clone(), None);
            queue.push_back(source.clone());
        }
        while let Some(current) = queue.pop_front() {
            let Some(node) = self.node(&current) else {
                continue;
            };
            for neighbor in &node.neighbors {
                if parent.contains_key(neighbor) {
                    continue;
                }
                if !self.is_traversable_main(neighbor) {
                    continue;
                }
                parent.insert(neighbor.clone(), Some(current.clone()));
                debug_assert!(parent.contains_key(neighbor));
                if neighbor == target_id {
                    let path = reconstruct_path(&parent, neighbor);
                    debug_assert_eq!(path.last(), Some(neighbor));
                    debug_assert!(path.first().is_some_and(|first| sources.contains(first)));
                    return Some(path);
                }
                queue.push_back(neighbor.clone());
            }
        }
        None
    }

    /// Search keystones, notables, ascendancies, and small passives by name and stats.
    pub fn search_nodes(&self, options: &SearchOptions<'_>) -> TreeSearchResult {
        let limit = options.limit.clamp(1, SEARCH_LIMIT_MAX);
        debug_assert!((1..=SEARCH_LIMIT_MAX).contains(&limit));
        let tokens = search_tokens(options.query);
        let ascendancy = options.ascendancy.filter(|value| !value.is_empty());
        let ascendancy_filter = ascendancy.map(|value| value.trim().to_lowercase());
        let class_origin = options.class_origin.filter(|value| !value.is_empty());
        let (origin_id, origin_distances) = match class_origin {
            Some(origin) => match self.resolve_start_id(origin) {
                (Some(id), _) => {
                    let distances = self.distances_from(&id).unwrap_or_default();
                    (Some(id), distances)
                }
                (None, _) => (None, HashMap::new()),
            },
            None => (None, HashMap::new()),
        };
        let context = SearchContext {
            options,
            tokens: &tokens,
            ascendancy_filter: ascendancy_filter.as_deref(),
            has_origin: origin_id.is_some(),
            origin_distances: &origin_distances,
        };
        let mut scored: Vec<ScoredEntry> = Vec::new();
        for node in &self.nodes {
            if let Some(entry) = self.score_node(node, &context) {
                scored.push(entry);
            }
        }
        scored.sort_by(|left, right| {
            left.negative_score
                .cmp(&right.negative_score)
                .then(left.distance.cmp(&right.distance))
                .then_with(|| left.entry.name.cmp(&right.entry.name))
        });
        let total_matches = scored.len();
        let results = scored
            .into_iter()
            .take(limit)
            .map(|scored| scored.entry)
            .collect();
        TreeSearchResult {
            tree_version: self.version.clone(),
            query: options.query.map(str::to_string),
            node_type: options.node_type.to_string(),
            class_origin: options.class_origin.map(str::to_string),
            ascendancy: options.ascendancy.map(str::to_string),
            total_matches,
            results,
        }
    }

    /// Plan a route from a class or node to at most eight targets.
    pub fn plan_path(&self, start: &str, targets: &[String]) -> PlanPathResult {
        let (start_id, start_label) = self.resolve_start_id(start);
        let Some(start_id) = start_id else {
            let classes: Vec<String> = self.class_start_ids.keys().cloned().collect();
            return PlanPathResult::Error(ErrorOutput {
                error: format!(
                    "Could not resolve starting class or node '{start}'. Valid classes: {}.",
                    classes.join(", ")
                ),
            });
        };
        if targets.is_empty() {
            return PlanPathResult::Error(ErrorOutput {
                error: "Provide at least one target Keystone or Notable name.".to_string(),
            });
        }
        let (remaining, mut not_found) = self.resolve_plan_targets(targets, &start_id);
        if remaining.is_empty() {
            return PlanPathResult::Error(ErrorOutput {
                error: format!(
                    "None of the target nodes were found on the main passive tree: {}",
                    list_repr(&not_found)
                ),
            });
        }
        let sources = BTreeSet::from([start_id.clone()]);
        let outcome = self.route_to_targets(&sources, &remaining);
        not_found.extend(outcome.unreachable);
        let start_is_free = self
            .node(&start_id)
            .is_some_and(|node| !node.classes_start.is_empty());
        let new_count = outcome.new_ids.len();
        let counted_ids = if start_is_free {
            outcome.new_ids
        } else {
            let mut ids = Vec::with_capacity(outcome.new_ids.len() + 1);
            ids.push(start_id);
            ids.extend(outcome.new_ids);
            ids
        };
        debug_assert!(counted_ids.len() >= new_count);
        let total_passive_points = counted_ids.len();
        let path: Vec<PlannedNode> = counted_ids
            .iter()
            .enumerate()
            .filter_map(|(index, id)| self.path_entry(id, index + 1))
            .collect();
        debug_assert!(path.len() <= counted_ids.len());
        let route = self.route_stats(&counted_ids);
        debug_assert!(outcome.steps.len() <= remaining.len());
        PlanPathResult::Planned(PathPlan {
            tree_version: self.version.clone(),
            start: start_label,
            total_passive_points,
            path,
            targets_reached: outcome.steps,
            not_found,
            route,
        })
    }

    /// Resolve up to eight target names, each to its copy nearest the start.
    fn resolve_plan_targets(
        &self,
        targets: &[String],
        start_id: &str,
    ) -> (Vec<(String, String)>, Vec<String>) {
        // One BFS from the start serves every target's nearest-copy choice.
        let start_distances = self.distances_from(start_id);
        debug_assert!(
            start_distances
                .as_ref()
                .is_some_and(|d| d.contains_key(start_id))
        );
        let mut remaining: Vec<(String, String)> = Vec::new();
        let mut not_found: Vec<String> = Vec::new();
        for target_name in targets.iter().take(TARGETS_MAX) {
            let candidates = self.candidate_ids(target_name, true);
            match nearest_candidate(candidates, start_distances.as_ref()) {
                Some(target_id) => remaining.push((target_name.clone(), target_id)),
                None => not_found.push(target_name.clone()),
            }
        }
        debug_assert!(remaining.len() + not_found.len() <= TARGETS_MAX);
        debug_assert!(remaining.iter().all(|(_, id)| self.node(id).is_some()));
        (remaining, not_found)
    }

    /// Plan the cheapest route from the nodes a character already has.
    pub fn plan_from_allocated(
        &self,
        allocated_ids: &[String],
        targets: &[String],
    ) -> PlanFromAllocatedResult {
        let sources = self.main_tree_sources(allocated_ids);
        if sources.is_empty() {
            return PlanFromAllocatedResult::Error(ErrorOutput {
                error: "None of the allocated node ids are main-tree nodes of the local passive \
                        tree. Pass the character's allocated node ids, or use a class name as the \
                        start instead."
                    .to_string(),
            });
        }
        if targets.is_empty() {
            return PlanFromAllocatedResult::Error(ErrorOutput {
                error: "Provide at least one target Keystone or Notable name.".to_string(),
            });
        }
        let distances = self.distances_from_set(&sources);
        let (remaining, not_found) = self.resolve_allocated_targets(targets, &distances);
        if remaining.is_empty() {
            return PlanFromAllocatedResult::Error(ErrorOutput {
                error: format!(
                    "None of the target nodes were found on the main passive tree: {}",
                    list_repr(&not_found)
                ),
            });
        }
        let outcome = self.route_to_targets(&sources, &remaining);
        PlanFromAllocatedResult::Planned(self.allocated_plan(&sources, outcome, not_found))
    }

    /// Keystones and notables not yet allocated, measured from the allocated set.
    pub fn find_nearby_unallocated(
        &self,
        allocated_ids: &[String],
        options: &NearbyOptions<'_>,
    ) -> NearbyResult {
        let sources = self.main_tree_sources(allocated_ids);
        if sources.is_empty() {
            return NearbyResult::Error(ErrorOutput {
                error: "None of the allocated node ids are main-tree nodes of the local passive \
                        tree."
                    .to_string(),
            });
        }
        let max_distance = options.max_distance.clamp(1, NEARBY_DISTANCE_MAX);
        let limit = options.limit.clamp(1, SEARCH_LIMIT_MAX);
        debug_assert!((1..=NEARBY_DISTANCE_MAX).contains(&max_distance));
        debug_assert!((1..=SEARCH_LIMIT_MAX).contains(&limit));
        let distances = self.distances_from_set(&sources);
        let nearby = self.nearby_from(&distances, max_distance, options.stat_filter);
        NearbyResult::Nearby(NearbyNodes {
            tree_version: self.version.clone(),
            anchor: format!("allocated tree ({} main-tree nodes)", sources.len()),
            max_distance,
            stat_filter: options.stat_filter.map(str::to_string),
            count: nearby.len(),
            nearby_nodes: nearby.into_iter().take(limit).collect(),
        })
    }

    /// Keystones and notables within a distance of an anchor, unallocated or not.
    pub fn find_nearby_notables(&self, anchor: &str, options: &NearbyOptions<'_>) -> NearbyResult {
        let (anchor_id, anchor_label) = self.resolve_start_id(anchor);
        let Some(anchor_id) = anchor_id else {
            return NearbyResult::Error(ErrorOutput {
                error: format!("Could not resolve anchor class or node '{anchor}'."),
            });
        };
        let max_distance = options.max_distance.clamp(1, NEARBY_DISTANCE_MAX);
        let limit = options.limit.clamp(1, SEARCH_LIMIT_MAX);
        debug_assert!((1..=NEARBY_DISTANCE_MAX).contains(&max_distance));
        debug_assert!((1..=SEARCH_LIMIT_MAX).contains(&limit));
        let distances = self.distances_from(&anchor_id).unwrap_or_default();
        let nearby = self.nearby_from(&distances, max_distance, options.stat_filter);
        NearbyResult::Nearby(NearbyNodes {
            tree_version: self.version.clone(),
            anchor: anchor_label,
            max_distance,
            stat_filter: options.stat_filter.map(str::to_string),
            count: nearby.len(),
            nearby_nodes: nearby.into_iter().take(limit).collect(),
        })
    }

    /// Describe every allocated node: named nodes with stats, small nodes counted and summed.
    pub fn summarize_allocated(
        &self,
        selected_ids: &[String],
        attribute_overrides: Option<&BTreeMap<String, Vec<String>>>,
    ) -> AllocatedSummary {
        let chosen = attribute_labels(attribute_overrides);
        let mut builder = SummaryBuilder::default();
        for raw in selected_ids {
            builder.add(self, raw, self.node(raw), &chosen);
        }
        builder.finish()
    }

    /// Compact x/y coordinates, types, and deduplicated edges for the tree canvas.
    pub fn layout(&self) -> TreeLayout {
        let mut nodes: Vec<LayoutNode> = Vec::with_capacity(self.nodes.len());
        let mut valid_ids: HashSet<&str> = HashSet::with_capacity(self.nodes.len());
        for node in &self.nodes {
            if node.is_only_image || node.ascendancy().is_some() {
                continue;
            }
            let Some(x) = node.x else {
                continue;
            };
            let Some(y) = node.y else {
                continue;
            };
            valid_ids.insert(node.id.as_str());
            nodes.push(LayoutNode {
                id: node.id.clone(),
                x,
                y,
                node_type: layout_node_type(node).to_string(),
                name: node.name.clone(),
                stats: node.stats.iter().take(LAYOUT_STATS_MAX).cloned().collect(),
            });
        }
        let mut edges: Vec<[String; 2]> = Vec::new();
        let mut seen_edges: HashSet<(String, String)> = HashSet::new();
        for node in &self.nodes {
            if !valid_ids.contains(node.id.as_str()) {
                continue;
            }
            for neighbor in &node.neighbors {
                if !valid_ids.contains(neighbor.as_str()) {
                    continue;
                }
                let edge = if node.id <= *neighbor {
                    (node.id.clone(), neighbor.clone())
                } else {
                    (neighbor.clone(), node.id.clone())
                };
                if seen_edges.insert(edge.clone()) {
                    edges.push([edge.0, edge.1]);
                }
            }
        }
        debug_assert!(nodes.len() <= self.nodes.len());
        debug_assert!(edges.iter().all(|[left, right]| {
            left <= right && valid_ids.contains(left.as_str()) && valid_ids.contains(right.as_str())
        }));
        TreeLayout {
            version: self.version.clone(),
            nodes,
            edges,
        }
    }

    fn is_traversable_main(&self, id: &str) -> bool {
        match self.node(id) {
            Some(node) => !node.is_only_image && node.ascendancy().is_none(),
            None => false,
        }
    }

    fn candidate_ids(&self, query: &str, main_tree_only: bool) -> Vec<String> {
        let key = query.trim().to_lowercase();
        let mut candidates = match self.names.index.get(&key) {
            Some(&index) => self.names.entries[index].1.clone(),
            None => {
                let mut matches: Vec<(u8, String)> = Vec::new();
                for (name_lower, ids) in &self.names.entries {
                    if !name_lower.contains(&key) {
                        continue;
                    }
                    for id in ids {
                        if main_tree_only && !self.is_traversable_main(id) {
                            continue;
                        }
                        let Some(node) = self.node(id) else {
                            continue;
                        };
                        let rank = if node.is_keystone {
                            0
                        } else if node.is_notable {
                            1
                        } else {
                            2
                        };
                        matches.push((rank, id.clone()));
                    }
                }
                matches.sort_by_key(|(rank, _)| *rank);
                matches.into_iter().map(|(_, id)| id).collect()
            }
        };
        if main_tree_only {
            candidates.retain(|id| self.is_traversable_main(id));
        }
        debug_assert!(candidates.len() <= self.nodes.len());
        candidates
    }

    fn distances_from(&self, start_id: &str) -> Option<HashMap<String, usize>> {
        self.node(start_id)?;
        let sources = BTreeSet::from([start_id.to_string()]);
        Some(self.distances_from_set(&sources))
    }

    fn distances_from_set(&self, sources: &BTreeSet<String>) -> HashMap<String, usize> {
        let mut distances: HashMap<String, usize> = HashMap::with_capacity(self.nodes.len());
        let mut queue: VecDeque<String> = VecDeque::with_capacity(sources.len());
        for source in sources {
            if self.node(source).is_none() {
                continue;
            }
            if distances.contains_key(source) {
                continue;
            }
            distances.insert(source.clone(), 0);
            queue.push_back(source.clone());
        }
        while let Some(current) = queue.pop_front() {
            let Some(distance) = distances.get(&current).copied() else {
                continue;
            };
            let Some(node) = self.node(&current) else {
                continue;
            };
            let next_distance = distance.saturating_add(1);
            for neighbor in &node.neighbors {
                if distances.contains_key(neighbor) {
                    continue;
                }
                if !self.is_traversable_main(neighbor) {
                    continue;
                }
                distances.insert(neighbor.clone(), next_distance);
                queue.push_back(neighbor.clone());
            }
        }
        debug_assert!(distances.len() <= self.nodes.len());
        debug_assert!(distances.keys().all(|id| self.node(id).is_some()));
        debug_assert!(
            distances
                .values()
                .all(|&distance| distance < self.nodes.len())
        );
        distances
    }

    fn main_tree_sources(&self, allocated_ids: &[String]) -> BTreeSet<String> {
        let mut sources = BTreeSet::new();
        for id in allocated_ids {
            if self.is_traversable_main(id) {
                sources.insert(id.clone());
            }
        }
        debug_assert!(sources.iter().all(|id| self.node(id).is_some()));
        debug_assert!(sources.len() <= allocated_ids.len());
        sources
    }

    fn nearby_from(
        &self,
        distances: &HashMap<String, usize>,
        max_distance: usize,
        stat_filter: Option<&str>,
    ) -> Vec<NearbyNode> {
        let tokens = search_tokens(stat_filter);
        let mut keys: Vec<&String> = distances.keys().collect();
        keys.sort();
        let mut nearby: Vec<(usize, u8, NearbyNode)> = Vec::new();
        for id in keys {
            let distance = distances[id];
            if distance == 0 || distance > max_distance {
                continue;
            }
            let Some(node) = self.node(id) else {
                continue;
            };
            let node_type = node.node_type();
            if node_type != "keystone" && node_type != "notable" {
                continue;
            }
            let haystack = format!(
                "{} {}",
                node.name.to_lowercase(),
                node.stats.join(" ").to_lowercase()
            );
            if !tokens.is_empty() && !tokens.iter().all(|token| haystack.contains(token)) {
                continue;
            }
            let rank = if node_type == "keystone" { 0 } else { 1 };
            nearby.push((
                distance,
                rank,
                NearbyNode {
                    name: node.name.clone(),
                    node_type: node_type.to_string(),
                    distance_points: distance,
                    stats: node.stats.clone(),
                },
            ));
        }
        nearby.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then(left.1.cmp(&right.1))
                .then_with(|| left.2.name.cmp(&right.2.name))
        });
        let result: Vec<NearbyNode> = nearby.into_iter().map(|(_, _, node)| node).collect();
        debug_assert!(result.len() <= distances.len());
        result
    }

    fn score_node(&self, node: &TreeNode, context: &SearchContext<'_>) -> Option<ScoredEntry> {
        if !score_node_matches(node, context) {
            return None;
        }
        let score = score_node_score(node, context)?;
        let distance = score_node_distance(context, &node.id);
        let entry = score_node_entry(node, context, distance);
        debug_assert_eq!(entry.id, node.id);
        debug_assert_eq!(
            entry.points_from_start.is_some(),
            context.has_origin && distance < UNREACHABLE_DISTANCE
        );
        Some(ScoredEntry {
            negative_score: -score,
            distance,
            entry,
        })
    }

    fn route_to_targets(
        &self,
        sources: &BTreeSet<String>,
        remaining: &[(String, String)],
    ) -> RouteOutcome {
        debug_assert!(!sources.is_empty());
        debug_assert!(!remaining.is_empty());
        debug_assert!(remaining.len() <= TARGETS_MAX);
        let mut allocated = sources.clone();
        let mut pending: Vec<(String, String)> = remaining.to_vec();
        let mut outcome = RouteOutcome::default();
        while !pending.is_empty() {
            debug_assert!(pending.len() <= remaining.len());
            let Some((index, path)) = self.best_pending_route(&allocated, &pending) else {
                for (target_name, _) in &pending {
                    outcome
                        .unreachable
                        .push(format!("{target_name} (unreachable)"));
                }
                break;
            };
            let (target_name, target_id) = pending.remove(index);
            let new_nodes: Vec<String> = path
                .into_iter()
                .filter(|id| !allocated.contains(id))
                .collect();
            debug_assert!(new_nodes.iter().all(|id| !allocated.contains(id)));
            let already_allocated = allocated.contains(&target_id);
            for id in &new_nodes {
                allocated.insert(id.clone());
            }
            debug_assert!(new_nodes.iter().all(|id| allocated.contains(id)));
            outcome.new_ids.extend(new_nodes.iter().cloned());
            let Some(target_node) = self.node(&target_id) else {
                outcome
                    .unreachable
                    .push(format!("{target_name} (unreachable)"));
                continue;
            };
            let mut step = TargetStep {
                target: target_node.name.clone(),
                node_type: target_node.node_type().to_string(),
                additional_points: new_nodes.len(),
                stats: target_node.stats.clone(),
                already_allocated: None,
            };
            if already_allocated {
                step.already_allocated = Some(true);
            }
            outcome.steps.push(step);
        }
        debug_assert!(outcome.steps.len() <= remaining.len());
        debug_assert!(outcome.new_ids.iter().all(|id| allocated.contains(id)));
        debug_assert_eq!(
            outcome.new_ids.iter().collect::<HashSet<_>>().len(),
            outcome.new_ids.len()
        );
        outcome
    }

    fn best_pending_route(
        &self,
        allocated: &BTreeSet<String>,
        pending: &[(String, String)],
    ) -> Option<(usize, Vec<String>)> {
        debug_assert!(!pending.is_empty());
        let mut best_index: Option<usize> = None;
        let mut best_path: Option<Vec<String>> = None;
        for (index, (_, target_id)) in pending.iter().enumerate() {
            let Some(path) = self.shortest_path_from_set(allocated, target_id) else {
                continue;
            };
            let better = match &best_path {
                None => true,
                Some(best) => path.len() < best.len(),
            };
            if better {
                best_path = Some(path);
                best_index = Some(index);
            }
        }
        debug_assert!(best_index.is_none_or(|index| index < pending.len()));
        debug_assert!(best_path.as_ref().is_none_or(|path| !path.is_empty()));
        match (best_index, best_path) {
            (Some(index), Some(path)) => Some((index, path)),
            _ => None,
        }
    }

    fn resolve_allocated_targets(
        &self,
        targets: &[String],
        distances: &HashMap<String, usize>,
    ) -> (Vec<(String, String)>, Vec<String>) {
        let mut remaining: Vec<(String, String)> = Vec::new();
        let mut not_found: Vec<String> = Vec::new();
        for target_name in targets.iter().take(TARGETS_MAX) {
            match self.resolve_allocated_target(target_name, distances) {
                Some(found) => remaining.push(found),
                None => not_found.push(target_name.clone()),
            }
        }
        debug_assert!(remaining.len() + not_found.len() <= TARGETS_MAX);
        (remaining, not_found)
    }

    fn resolve_allocated_target(
        &self,
        target_name: &str,
        distances: &HashMap<String, usize>,
    ) -> Option<(String, String)> {
        let key = target_name.trim();
        if is_node_id(key) && self.is_traversable_main(key) {
            let label = self
                .node(key)
                .map(|node| node.name.clone())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| key.to_string());
            return Some((label, key.to_string()));
        }
        let candidates = self.candidate_ids(key, true);
        debug_assert!(candidates.iter().all(|id| self.is_traversable_main(id)));
        let nearest = candidates.iter().min_by_key(|id| {
            distances
                .get(id.as_str())
                .copied()
                .unwrap_or(UNREACHABLE_DISTANCE)
        });
        nearest.map(|id| (target_name.to_string(), id.clone()))
    }

    fn allocated_plan(
        &self,
        sources: &BTreeSet<String>,
        outcome: RouteOutcome,
        mut not_found: Vec<String>,
    ) -> AllocatedPlan {
        debug_assert!(!sources.is_empty());
        not_found.extend(outcome.unreachable);
        let new_points = outcome.new_ids.len();
        let path: Vec<PlannedNode> = outcome
            .new_ids
            .iter()
            .enumerate()
            .filter_map(|(index, id)| self.path_entry(id, index + 1))
            .collect();
        debug_assert!(path.len() <= new_points);
        let route = self.route_stats(&outcome.new_ids);
        AllocatedPlan {
            tree_version: self.version.clone(),
            start: format!("allocated tree ({} main-tree nodes)", sources.len()),
            new_points,
            path,
            targets_reached: outcome.steps,
            not_found,
            route,
        }
    }

    fn path_entry(&self, id: &str, order: usize) -> Option<PlannedNode> {
        debug_assert!(!id.is_empty());
        debug_assert!(order > 0);
        let node = self.node(id)?;
        debug_assert_eq!(node.id, id);
        Some(PlannedNode {
            order,
            id: id.to_string(),
            name: node.name.clone(),
            node_type: node.node_type().to_string(),
            stats: node.stats.clone(),
        })
    }

    fn route_stats(&self, node_ids: &[String]) -> RouteStats {
        let mut all_stat_lines: Vec<String> = Vec::new();
        let mut notables_on_path: Vec<NotableOnPath> = Vec::new();
        let mut jewel_sockets = 0;
        for id in node_ids {
            let Some(node) = self.node(id) else {
                continue;
            };
            all_stat_lines.extend(node.stats.iter().cloned());
            let node_type = node.node_type();
            if node_type == "keystone" || node_type == "notable" {
                notables_on_path.push(NotableOnPath {
                    name: node.name.clone(),
                    node_type: node_type.to_string(),
                    stats: node.stats.clone(),
                });
            } else if node_type == "jewel_socket" {
                jewel_sockets += 1;
            }
        }
        let aggregated_stats = aggregate_stats(&all_stat_lines);
        debug_assert!(notables_on_path.len() <= node_ids.len());
        debug_assert!(jewel_sockets <= node_ids.len());
        debug_assert!(aggregated_stats.len() <= all_stat_lines.len());
        RouteStats {
            notables_and_keystones_on_path: notables_on_path,
            jewel_sockets_on_path: jewel_sockets,
            aggregated_stats,
        }
    }
}

/// The outcome of one greedy multi-target route.
#[derive(Debug, Default)]
struct RouteOutcome {
    steps: Vec<TargetStep>,
    new_ids: Vec<String>,
    unreachable: Vec<String>,
}

/// One scored search hit, kept with its sort keys.
#[derive(Debug)]
struct ScoredEntry {
    negative_score: i64,
    distance: usize,
    entry: TreeSearchEntry,
}

/// The immutable inputs shared by every scored search node.
struct SearchContext<'a> {
    options: &'a SearchOptions<'a>,
    tokens: &'a [String],
    ascendancy_filter: Option<&'a str>,
    has_origin: bool,
    origin_distances: &'a HashMap<String, usize>,
}

/// Whether a node passes the search filters before it is scored.
fn score_node_matches(node: &TreeNode, context: &SearchContext<'_>) -> bool {
    if node.is_only_image || !node.classes_start.is_empty() {
        return false;
    }
    if let Some(filter) = context.ascendancy_filter {
        let node_ascendancy = node.ascendancy().unwrap_or("").to_lowercase();
        if !node_ascendancy.contains(filter) {
            return false;
        }
    } else if !score_node_type_matches(context.options.node_type, node) {
        return false;
    }
    !(node.name.is_empty() && node.stats.is_empty())
}

/// The node-type filter, including the "all" default that hides plain ascendancy nodes.
fn score_node_type_matches(wanted: &str, node: &TreeNode) -> bool {
    let node_type = node.node_type();
    if wanted == "all" {
        return node_type != "ascendancy" || node.is_notable || node.is_keystone;
    }
    match wanted {
        "keystone" => node_type == "keystone",
        "notable" => node_type == "notable",
        "ascendancy" => node_type == "ascendancy",
        "small" => node_type == "small",
        _ => true,
    }
}

/// Token score: +4 per name hit, +2 per stat hit, plus the type bonus.
fn score_node_score(node: &TreeNode, context: &SearchContext<'_>) -> Option<i64> {
    let name_haystack = node.name.to_lowercase();
    let stats_haystack = node.stats.join(" ").to_lowercase();
    let mut score: i64 = if context.tokens.is_empty() {
        1
    } else {
        let haystack = format!("{name_haystack} {stats_haystack}");
        if !context.tokens.iter().all(|token| haystack.contains(token)) {
            return None;
        }
        let name_hits = context
            .tokens
            .iter()
            .filter(|token| name_haystack.contains(*token));
        let stats_hits = context
            .tokens
            .iter()
            .filter(|token| stats_haystack.contains(*token));
        name_hits.count() as i64 * 4 + stats_hits.count() as i64 * 2
    };
    match node.node_type() {
        "keystone" => score += 6,
        "notable" => score += 4,
        "ascendancy" => score += 5,
        _ => {}
    }
    debug_assert!(score >= 1);
    Some(score)
}

/// Distance from the class origin, or the unreachable sentinel without one.
fn score_node_distance(context: &SearchContext<'_>, id: &str) -> usize {
    if !context.has_origin {
        return UNREACHABLE_DISTANCE;
    }
    context
        .origin_distances
        .get(id)
        .copied()
        .unwrap_or(UNREACHABLE_DISTANCE)
}

/// Build the public search entry for a node that passed the filters.
fn score_node_entry(
    node: &TreeNode,
    context: &SearchContext<'_>,
    distance: usize,
) -> TreeSearchEntry {
    let mut entry = TreeSearchEntry {
        id: node.id.clone(),
        name: node.name.clone(),
        node_type: node.node_type().to_string(),
        stats: node.stats.clone(),
        ascendancy: None,
        points_from_start: None,
        reminder: None,
    };
    if let Some(ascendancy) = node.ascendancy() {
        entry.ascendancy = Some(ascendancy.to_string());
    }
    if context.has_origin && distance < UNREACHABLE_DISTANCE {
        entry.points_from_start = Some(distance);
    }
    if !node.reminder_text.is_empty() {
        entry.reminder = Some(node.reminder_text.clone());
    }
    debug_assert!(entry.ascendancy.is_none() || node.ascendancy().is_some());
    debug_assert!(entry.reminder.is_none() || !node.reminder_text.is_empty());
    entry
}

/// Accumulates the allocated summary while ids are visited once.
#[derive(Default)]
struct SummaryBuilder {
    ascendancy: Vec<NamedNode>,
    keystones: Vec<NamedNode>,
    notables: Vec<NamedNode>,
    small_counts: BTreeMap<String, usize>,
    all_stats: Vec<String>,
    small_stats: Vec<String>,
    jewel_sockets: usize,
    unknown: usize,
    passive_points: usize,
    ascendancy_points: usize,
    seen: HashSet<String>,
}

impl SummaryBuilder {
    fn add(
        &mut self,
        tree: &PassiveTree,
        id: &str,
        node: Option<&TreeNode>,
        chosen: &HashMap<String, &'static str>,
    ) {
        if !self.seen.insert(id.to_string()) {
            return;
        }
        let Some(node) = node else {
            self.unknown += 1;
            return;
        };
        let node_type = node.node_type();
        if node_type == "class_start" {
            return;
        }
        if node_type == "ascendancy" {
            if !node.is_ascendancy_start {
                self.ascendancy_points += 1;
            }
        } else {
            self.passive_points += 1;
        }
        let mut stats = node.stats.clone();
        if let Some(label) = chosen.get(id) {
            stats = stats
                .iter()
                .map(|stat| stat.replace("any Attribute", label))
                .collect();
        }
        if node_type == "jewel_socket" {
            self.jewel_sockets += 1;
            return;
        }
        if node_type == "ascendancy" {
            if !stats.is_empty() {
                self.ascendancy.push(NamedNode {
                    id: id.to_string(),
                    name: node.name.clone(),
                    stats: stats.clone(),
                    ascendancy: Some(node.ascendancy().unwrap_or("").to_string()),
                });
                self.all_stats.extend(stats);
            }
            return;
        }
        self.all_stats.extend(stats.iter().cloned());
        match node_type {
            "keystone" => self.keystones.push(named_node(id, node, stats)),
            "notable" => self.notables.push(named_node(id, node, stats)),
            _ => {
                let label = if node.name.is_empty() {
                    "Passive".to_string()
                } else {
                    node.name.clone()
                };
                *self.small_counts.entry(label).or_insert(0) += 1;
                self.small_stats.extend(stats);
            }
        }
        debug_assert!(tree.node(id).is_some());
    }

    fn finish(self) -> AllocatedSummary {
        let mut small: Vec<SmallCount> = self
            .small_counts
            .into_iter()
            .map(|(name, count)| SmallCount { name, count })
            .collect();
        small.sort_by(|left, right| {
            right
                .count
                .cmp(&left.count)
                .then_with(|| left.name.cmp(&right.name))
        });
        let small_totals = aggregate_stats(&self.small_stats);
        let totals = aggregate_stats(&self.all_stats);
        AllocatedSummary {
            total: self.seen.len(),
            passive_points: self.passive_points,
            ascendancy_points: self.ascendancy_points,
            ascendancy: self.ascendancy,
            keystones: self.keystones,
            notables: self.notables,
            small,
            small_totals,
            totals,
            jewel_sockets: self.jewel_sockets,
            unknown: self.unknown,
        }
    }
}

fn named_node(id: &str, node: &TreeNode, stats: Vec<String>) -> NamedNode {
    NamedNode {
        id: id.to_string(),
        name: node.name.clone(),
        stats,
        ascendancy: None,
    }
}

fn build_class_start_ids(nodes: &[TreeNode]) -> BTreeMap<String, String> {
    let mut starts = BTreeMap::new();
    for node in nodes {
        for class_name in &node.classes_start {
            starts.insert(class_name.trim().to_lowercase(), node.id.clone());
        }
    }
    starts
}

fn build_ascendancy_to_class(classes: &[TreeClass]) -> HashMap<String, String> {
    let mut mapping = HashMap::new();
    for class in classes {
        let class_name = class.name.trim().to_lowercase();
        for ascendancy in &class.ascendancies {
            if ascendancy.is_empty() {
                continue;
            }
            mapping.insert(ascendancy.trim().to_lowercase(), class_name.clone());
        }
    }
    mapping
}

/// Node names in file order, plus a lowercase exact-name lookup.
#[derive(Debug, Default, Clone)]
struct NameIndex {
    entries: Vec<(String, Vec<String>)>,
    index: HashMap<String, usize>,
}

fn build_name_index(nodes: &[TreeNode]) -> NameIndex {
    let mut names = NameIndex::default();
    for node in nodes {
        let name = node.name.trim();
        if name.is_empty() || node.is_only_image {
            continue;
        }
        let key = name.to_lowercase();
        match names.index.get(&key) {
            Some(&position) => names.entries[position].1.push(node.id.clone()),
            None => {
                names.index.insert(key.clone(), names.entries.len());
                names.entries.push((key, vec![node.id.clone()]));
            }
        }
    }
    debug_assert!(names.entries.len() <= nodes.len());
    names
}

fn reconstruct_path(parent: &HashMap<String, Option<String>>, target: &str) -> Vec<String> {
    let mut path: Vec<String> = Vec::new();
    let mut current = Some(target.to_string());
    while let Some(node) = current {
        path.push(node.clone());
        current = parent.get(&node).cloned().flatten();
    }
    path.reverse();
    debug_assert_eq!(path.last().map(String::as_str), Some(target));
    debug_assert_eq!(path.iter().collect::<HashSet<_>>().len(), path.len());
    debug_assert!(path.len() <= parent.len());
    path
}

/// Pick the candidate nearest the anchor. The sort is stable, so ties keep candidate order.
fn nearest_candidate(
    mut candidates: Vec<String>,
    distances: Option<&HashMap<String, usize>>,
) -> Option<String> {
    let count = candidates.len();
    if count > 1
        && let Some(distances) = distances
    {
        candidates.sort_by_key(|id| distances.get(id).copied().unwrap_or(UNREACHABLE_DISTANCE));
    }
    debug_assert_eq!(candidates.len(), count);
    candidates.into_iter().next()
}

fn layout_node_type(node: &TreeNode) -> &'static str {
    if node.is_keystone {
        "keystone"
    } else if node.is_notable {
        "notable"
    } else if node.is_jewel_socket {
        "jewel"
    } else if !node.classes_start.is_empty() {
        "start"
    } else {
        "small"
    }
}

fn is_node_id(key: &str) -> bool {
    !key.is_empty() && key.chars().all(|character| character.is_ascii_digit())
}

fn search_tokens(query: Option<&str>) -> Vec<String> {
    let Some(query) = query else {
        return Vec::new();
    };
    token_regex()
        .find_iter(query)
        .map(|found| found.as_str().to_lowercase())
        .filter(|token| token.len() >= 2)
        .collect()
}

fn attribute_labels(
    overrides: Option<&BTreeMap<String, Vec<String>>>,
) -> HashMap<String, &'static str> {
    let mut chosen = HashMap::new();
    let Some(overrides) = overrides else {
        return chosen;
    };
    for (key, ids) in overrides {
        let label = match key.as_str() {
            "str" => "Strength",
            "dex" => "Dexterity",
            "int" => "Intelligence",
            _ => continue,
        };
        for id in ids {
            chosen.insert(id.clone(), label);
        }
    }
    chosen
}

fn title_case(text: &str) -> String {
    let mut titled = String::with_capacity(text.len());
    let mut previous_is_letter = false;
    for character in text.chars() {
        if character.is_alphabetic() {
            if previous_is_letter {
                titled.extend(character.to_lowercase());
            } else {
                titled.extend(character.to_uppercase());
            }
            previous_is_letter = true;
        } else {
            titled.push(character);
            previous_is_letter = false;
        }
    }
    titled
}

fn list_repr(items: &[String]) -> String {
    let rendered: Vec<String> = items
        .iter()
        .map(|item| format!("'{}'", item.replace('\\', "\\\\").replace('\'', "\\'")))
        .collect();
    format!("[{}]", rendered.join(", "))
}

fn normalize_whitespace(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn format_stat_total(total: f64) -> String {
    if total.is_nan() {
        return "nan".to_string();
    }
    if total == 0.0 {
        return "0".to_string();
    }
    if total.fract() == 0.0 {
        return format!("{total:.0}");
    }
    let formatted = format!("{total:.2}");
    formatted
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

/// Deterministically sum identical numeric passive stat templates.
fn aggregate_stats(stat_lines: &[String]) -> Vec<String> {
    let regex = number_token_regex();
    let mut grouped: Vec<(String, Vec<f64>)> = Vec::new();
    let mut group_index: HashMap<String, usize> = HashMap::new();
    let mut non_numeric: Vec<String> = Vec::new();
    let mut non_numeric_seen: HashSet<String> = HashSet::new();
    for line in stat_lines {
        let clean = normalize_whitespace(line);
        if clean.is_empty() {
            continue;
        }
        let numbers: Vec<&str> = regex
            .find_iter(&clean)
            .map(|found| found.as_str())
            .collect();
        if numbers.len() == 1 {
            let template = regex.replace(&clean, "{N}").into_owned();
            let Ok(value) = numbers[0].parse::<f64>() else {
                debug_assert!(false, "number token must parse");
                continue;
            };
            match group_index.get(&template) {
                Some(&index) => grouped[index].1.push(value),
                None => {
                    group_index.insert(template.clone(), grouped.len());
                    grouped.push((template, vec![value]));
                }
            }
        } else if non_numeric_seen.insert(clean.clone()) {
            non_numeric.push(clean);
        }
    }
    let mut summary: Vec<String> = Vec::with_capacity(grouped.len() + non_numeric.len());
    for (template, values) in grouped {
        let total: f64 = values.iter().sum();
        let mut formatted = format_stat_total(total);
        let positive_prefix = template.starts_with("{N}") && total > 0.0;
        if positive_prefix
            && stat_lines.iter().any(|line| {
                let clean = normalize_whitespace(line);
                clean.trim_start().starts_with('+') && regex.replace(&clean, "{N}") == template
            })
        {
            formatted.insert(0, '+');
        }
        summary.push(template.replace("{N}", &formatted));
    }
    summary.extend(non_numeric);
    debug_assert!(summary.len() <= stat_lines.len());
    summary
}

fn number_token_regex() -> &'static Regex {
    static NUMBER_TOKEN: OnceLock<Regex> = OnceLock::new();
    NUMBER_TOKEN
        .get_or_init(|| Regex::new(r"[+-]?\d+(?:\.\d+)?").expect("number token regex is valid"))
}

fn token_regex() -> &'static Regex {
    static TOKEN: OnceLock<Regex> = OnceLock::new();
    TOKEN.get_or_init(|| Regex::new(r"[a-zA-Z0-9%+-]+").expect("token regex is valid"))
}
