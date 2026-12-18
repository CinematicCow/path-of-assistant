//! One owned application state with bounded collections and two snapshot scenes.

use rune::{AppHandle, TextEdit};

use crate::bridge::Bridge;

/// Bounds for every collection the UI fills from the backend.
pub const MAX_ENV_GROUPS: usize = 16;
pub const MAX_SESSIONS_PER_GROUP: usize = 32;
pub const MAX_MESSAGES: usize = 200;
pub const MAX_MESSAGE_CHARS: usize = 16_000;
pub const MAX_TOKEN_CHARS: usize = 32;
pub const MAX_COMPARISONS: usize = 4;
pub const MAX_STATUSES: usize = 8;
pub const MAX_SOURCES: usize = 8;
pub const MAX_ATTACHMENTS: usize = 8;
pub const MAX_IMAGES: usize = 8;
pub const MAX_ITEMS: usize = 32;
pub const MAX_SKILLS: usize = 32;
pub const MAX_SUPPORTS: usize = 8;
pub const MAX_PASSIVES: usize = 128;
pub const MAX_SELECTED_NODES: usize = 64;
pub const MAX_LOCAL_CHANGES: usize = 32;
pub const MAX_MEMORY_NOTES: usize = 32;
pub const MAX_TITLE_CHARS: usize = 120;
pub const MAX_NOTICE_CHARS: usize = 240;
pub const MAX_PROMPT_CHARS: usize = 2_000;

/// Pushes `value`, dropping the oldest entries until the bound is reached.
pub fn push_bounded<T>(items: &mut Vec<T>, value: T, max: usize) {
    assert!(max > 0, "a bounded collection needs a positive bound");
    // Bounded: every pass removes one entry, so at most items.len() passes.
    while items.len() >= max {
        items.remove(0);
    }
    items.push(value);
    debug_assert!(items.len() <= max);
}

/// Shortens `value` to at most `max_chars` characters, marking a cut with an ellipsis.
pub fn clamp_text(value: &str, max_chars: usize) -> String {
    assert!(max_chars > 0, "max_chars must be positive");
    let count = value.chars().count();
    if count <= max_chars {
        return value.to_owned();
    }
    let mut out: String = value.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    debug_assert_eq!(out.chars().count(), max_chars);
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionSummary {
    pub id: u64,
    pub title: String,
    pub memory: String,
}

impl SessionSummary {
    pub fn new(id: u64, title: &str, memory: &str) -> Self {
        assert!(id > 0, "session ids start at one");
        Self {
            id,
            title: clamp_text(title, MAX_TITLE_CHARS),
            memory: clamp_text(memory, MAX_TITLE_CHARS),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvGroup {
    pub key: String,
    pub title: String,
    pub is_build_env: bool,
    pub collapsed: bool,
    pub sessions: Vec<SessionSummary>,
}

impl EnvGroup {
    pub fn new(key: &str, title: &str, is_build_env: bool) -> Self {
        assert!(!key.is_empty(), "an environment needs a key");
        assert!(!title.is_empty(), "an environment needs a title");
        Self {
            key: clamp_text(key, MAX_TITLE_CHARS),
            title: clamp_text(title, MAX_TITLE_CHARS),
            is_build_env,
            collapsed: false,
            sessions: Vec::new(),
        }
    }

    pub fn push_session(&mut self, session: SessionSummary) {
        push_bounded(&mut self.sessions, session, MAX_SESSIONS_PER_GROUP);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionsState {
    pub groups: Vec<EnvGroup>,
    pub active_session: Option<u64>,
    pub next_id: u64,
}

impl SessionsState {
    pub fn find(&self, id: u64) -> Option<&SessionSummary> {
        self.groups
            .iter()
            .flat_map(|group| group.sessions.iter())
            .find(|session| session.id == id)
    }

    pub fn select(&mut self, id: u64) -> bool {
        if self.find(id).is_none() {
            debug_assert_ne!(self.active_session, Some(id));
            return false;
        }
        self.active_session = Some(id);
        debug_assert_eq!(self.active_session, Some(id));
        debug_assert!(self.find(id).is_some());
        true
    }

    pub fn delete(&mut self, id: u64) -> bool {
        let mut removed = false;
        for group in &mut self.groups {
            let before = group.sessions.len();
            group.sessions.retain(|session| session.id != id);
            removed |= group.sessions.len() != before;
        }
        self.groups.retain(|group| !group.sessions.is_empty());
        if removed && self.active_session == Some(id) {
            self.active_session = self
                .groups
                .iter()
                .flat_map(|g| g.sessions.iter())
                .next()
                .map(|s| s.id);
        }
        debug_assert!(self.groups.iter().all(|group| !group.sessions.is_empty()));
        debug_assert!(!removed || self.find(id).is_none());
        if let Some(active) = self.active_session {
            debug_assert!(self.find(active).is_some(), "the selection stays listed");
        }
        removed
    }

    pub fn active_title(&self) -> &str {
        self.active_session
            .and_then(|id| self.find(id))
            .map_or("New chat", |session| session.title.as_str())
    }

    /// Replaces the groups with a backend answer, keeping the selection when it survives.
    pub fn replace(&mut self, groups: Vec<EnvGroup>) -> bool {
        if groups.is_empty() {
            return false;
        }
        let capped: Vec<EnvGroup> = groups.into_iter().take(MAX_ENV_GROUPS).collect();
        let active = self.active_session.filter(|id| {
            capped
                .iter()
                .flat_map(|g| g.sessions.iter())
                .any(|s| s.id == *id)
        });
        let changed = self.groups != capped;
        self.groups = capped;
        self.active_session = active.or_else(|| {
            self.groups
                .first()
                .and_then(|g| g.sessions.first())
                .map(|s| s.id)
        });
        debug_assert!(self.groups.len() <= MAX_ENV_GROUPS);
        if let Some(active) = self.active_session {
            debug_assert!(self.find(active).is_some(), "the selection stays listed");
        }
        changed
    }

    pub fn sample() -> Self {
        let mut general = EnvGroup::new("general", "General", false);
        general.push_session(SessionSummary::new(
            1,
            "Welcome to PoE 2 Assistant",
            "Level 92 Ranger",
        ));
        general.push_session(SessionSummary::new(
            2,
            "Ranger leveling plan",
            "Lightning Arrow",
        ));
        let mut build = EnvGroup::new("build-stormweaver", "Stormweaver Archmage", true);
        build.push_session(SessionSummary::new(
            3,
            "Archmage mana stacker",
            "92 Sorceress",
        ));
        build.push_session(SessionSummary::new(
            4,
            "Ring upgrade review",
            "Sapphire Ring",
        ));
        let mut crafting = EnvGroup::new("crafting", "Crafting notes", false);
        crafting.push_session(SessionSummary::new(5, "Essence odds", "No build"));
        Self {
            groups: vec![general, build, crafting],
            active_session: Some(3),
            next_id: 6,
        }
    }
}

/// The same groups a worker returns on a session list refresh.
pub fn worker_env_groups() -> Vec<EnvGroup> {
    SessionsState::sample().groups
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageRole {
    User,
    Assistant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComparisonVerdict {
    Upgrade,
    Sidegrade,
    Downgrade,
    Inspect,
}

impl ComparisonVerdict {
    pub fn label(self) -> &'static str {
        match self {
            Self::Upgrade => "Upgrade",
            Self::Sidegrade => "Sidegrade",
            Self::Downgrade => "Downgrade",
            Self::Inspect => "Inspect",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ComparisonSummary {
    pub verdict: ComparisonVerdict,
    pub slot: String,
    pub candidate: String,
    pub equipped: Option<String>,
    pub summary: String,
    pub dps_percent: Option<f32>,
    pub resistance_impact: Vec<(String, i16)>,
    pub warnings: Vec<String>,
}

impl ComparisonSummary {
    pub fn new(verdict: ComparisonVerdict, slot: &str, candidate: &str, summary: &str) -> Self {
        assert!(!slot.is_empty(), "a comparison needs a slot");
        assert!(!candidate.is_empty(), "a comparison needs a candidate");
        Self {
            verdict,
            slot: clamp_text(slot, MAX_TITLE_CHARS),
            candidate: clamp_text(candidate, MAX_TITLE_CHARS),
            equipped: None,
            summary: clamp_text(summary, MAX_NOTICE_CHARS),
            dps_percent: None,
            resistance_impact: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub fn with_equipped(mut self, equipped: &str) -> Self {
        self.equipped = Some(clamp_text(equipped, MAX_TITLE_CHARS));
        self
    }

    pub fn with_dps_percent(mut self, percent: f32) -> Self {
        assert!(percent.is_finite(), "a dps delta must be finite");
        self.dps_percent = Some(percent);
        self
    }

    pub fn push_resistance(&mut self, name: &str, delta: i16) {
        push_bounded(
            &mut self.resistance_impact,
            (clamp_text(name, 24), delta),
            MAX_SUPPORTS,
        );
    }

    pub fn push_warning(&mut self, warning: &str) {
        push_bounded(
            &mut self.warnings,
            clamp_text(warning, MAX_NOTICE_CHARS),
            MAX_SUPPORTS,
        );
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChatMessage {
    pub id: u64,
    pub role: MessageRole,
    pub content: String,
    pub streaming: bool,
    pub error: Option<String>,
    pub statuses: Vec<String>,
    pub sources: Vec<String>,
    pub comparisons: Vec<ComparisonSummary>,
}

impl ChatMessage {
    pub fn user(id: u64, content: &str) -> Self {
        assert!(id > 0, "message ids start at one");
        assert!(!content.is_empty(), "a user message carries text");
        Self {
            id,
            role: MessageRole::User,
            content: clamp_text(content, MAX_MESSAGE_CHARS),
            streaming: false,
            error: None,
            statuses: Vec::new(),
            sources: Vec::new(),
            comparisons: Vec::new(),
        }
    }

    pub fn assistant(id: u64) -> Self {
        assert!(id > 0, "message ids start at one");
        Self {
            id,
            role: MessageRole::Assistant,
            content: String::new(),
            streaming: true,
            error: None,
            statuses: Vec::new(),
            sources: Vec::new(),
            comparisons: Vec::new(),
        }
    }

    pub fn push_status(&mut self, status: &str) {
        push_bounded(
            &mut self.statuses,
            clamp_text(status, MAX_NOTICE_CHARS),
            MAX_STATUSES,
        );
    }

    pub fn push_comparison(&mut self, comparison: ComparisonSummary) {
        push_bounded(&mut self.comparisons, comparison, MAX_COMPARISONS);
    }

    pub fn fail(&mut self, error: &str) {
        assert!(!error.is_empty(), "an error carries text");
        self.error = Some(clamp_text(error, MAX_NOTICE_CHARS));
        self.streaming = false;
    }
}

#[derive(Clone, Default)]
pub struct ChatState {
    pub messages: Vec<ChatMessage>,
    pub composer: TextEdit,
    pub attachments: Vec<Attachment>,
    pub images: Vec<String>,
    pub next_id: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attachment {
    pub name: String,
}

impl ChatState {
    fn next_id(&mut self) -> u64 {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        self.next_id
    }

    pub fn push(&mut self, message: ChatMessage) {
        push_bounded(&mut self.messages, message, MAX_MESSAGES);
    }

    pub fn push_user(&mut self, content: &str) -> u64 {
        let id = self.next_id();
        self.push(ChatMessage::user(id, content));
        id
    }

    pub fn push_assistant(&mut self) -> u64 {
        let id = self.next_id();
        self.push(ChatMessage::assistant(id));
        id
    }

    pub fn streaming(&self) -> Option<u64> {
        self.messages
            .iter()
            .rev()
            .find(|message| message.streaming)
            .map(|message| message.id)
    }

    /// Appends one worker token; false when the message is gone or full.
    pub fn append_token(&mut self, id: u64, token: &str) -> bool {
        assert!(!token.is_empty(), "a token carries text");
        assert!(
            token.chars().count() <= MAX_TOKEN_CHARS,
            "a token exceeds the bound"
        );
        let Some(message) = self.messages.iter_mut().find(|message| message.id == id) else {
            return false;
        };
        if !message.streaming {
            return false;
        }
        if message.content.chars().count() + token.chars().count() > MAX_MESSAGE_CHARS {
            message.streaming = false;
            return false;
        }
        message.content.push_str(token);
        true
    }

    pub fn finish(&mut self, id: u64) -> bool {
        let Some(message) = self.messages.iter_mut().find(|message| message.id == id) else {
            return false;
        };
        if !message.streaming {
            return false;
        }
        message.streaming = false;
        true
    }

    pub fn fail(&mut self, id: u64, error: &str) -> bool {
        let Some(message) = self.messages.iter_mut().find(|message| message.id == id) else {
            return false;
        };
        message.fail(error);
        true
    }

    pub fn sample() -> Self {
        let mut state = Self::default();
        state.push_user("How do I cap my resistances without losing DPS? My fire res is 42%.");
        let reply_id = state.push_assistant();
        if let Some(reply) = state.messages.iter_mut().find(|m| m.id == reply_id) {
            reply.content.push_str(
                "Your rings carry the cheapest fire resistance. Swap the amethyst ring for a \
                 two-stone ring: it keeps chaos capped and adds 25% fire.\n",
            );
            reply.push_status("Read the equipped rings");
            reply.push_status("Compared 3 candidate slots");
            let mut card = ComparisonSummary::new(
                ComparisonVerdict::Upgrade,
                "Ring 1",
                "Two-Stone Ring of the Prism",
                "25% more fire resistance, 8% less DPS.",
            )
            .with_equipped("Amethyst Ring");

            card = card.with_dps_percent(-8.0);
            card.push_resistance("Fire", 25);
            card.push_resistance("Chaos", -3);
            card.push_warning("Chaos resistance drops below the cap.");
            reply.push_comparison(card);
            reply.streaming = false;
        }
        state.push_user("Compare this ring against my equipped one.");
        let compare_id = state.push_assistant();
        if let Some(reply) = state.messages.iter_mut().find(|m| m.id == compare_id) {
            reply
                .content
                .push_str("The candidate wins on resistances and loses little damage. ");
            reply.content.push_str(crate::theme::TURKISH_SAMPLE);
            reply.streaming = false;
        }
        state
            .composer
            .replace_text("Which support gem swap gives the biggest damage boost?");
        state
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorkspaceTab {
    #[default]
    Equipment,
    Skills,
    PassiveTree,
}

impl WorkspaceTab {
    pub const ALL: [WorkspaceTab; 3] = [Self::Equipment, Self::Skills, Self::PassiveTree];

    pub fn label(self) -> &'static str {
        match self {
            Self::Equipment => "Equipment",
            Self::Skills => "Skills",
            Self::PassiveTree => "Passive Tree",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Equipment => "tab-equipment",
            Self::Skills => "tab-skills",
            Self::PassiveTree => "tab-tree",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rarity {
    #[default]
    Normal,
    Magic,
    Rare,
    Unique,
}

impl Rarity {
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Magic => "Magic",
            Self::Rare => "Rare",
            Self::Unique => "Unique",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildItem {
    pub slot: String,
    pub name: String,
    pub rarity: Rarity,
}

impl BuildItem {
    pub fn new(slot: &str, name: &str, rarity: Rarity) -> Self {
        assert!(!slot.is_empty(), "an item needs a slot");
        assert!(!name.is_empty(), "an item needs a name");
        Self {
            slot: clamp_text(slot, MAX_TITLE_CHARS),
            name: clamp_text(name, MAX_TITLE_CHARS),
            rarity,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillSummary {
    pub name: String,
    pub level: u8,
    pub supports: Vec<String>,
}

impl SkillSummary {
    pub fn new(name: &str, level: u8) -> Self {
        assert!(!name.is_empty(), "a skill needs a name");
        assert!((1..=40).contains(&level), "a gem level is out of range");
        Self {
            name: clamp_text(name, MAX_TITLE_CHARS),
            level,
            supports: Vec::new(),
        }
    }

    pub fn push_support(&mut self, support: &str) {
        push_bounded(
            &mut self.supports,
            clamp_text(support, MAX_TITLE_CHARS),
            MAX_SUPPORTS,
        );
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PassiveNode {
    pub id: u16,
    pub name: String,
    pub allocated: bool,
}

impl PassiveNode {
    pub fn new(id: u16, name: &str, allocated: bool) -> Self {
        assert!(id > 0, "passive node ids start at one");
        assert!(!name.is_empty(), "a passive node needs a name");
        Self {
            id,
            name: clamp_text(name, MAX_TITLE_CHARS),
            allocated,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Resistances {
    pub fire: i16,
    pub cold: i16,
    pub lightning: i16,
    pub chaos: i16,
}

impl Resistances {
    pub fn entries(self) -> [(&'static str, i16); 4] {
        [
            ("Fire", self.fire),
            ("Cold", self.cold),
            ("Lightning", self.lightning),
            ("Chaos", self.chaos),
        ]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PobStats {
    pub dps: f64,
    pub life: i64,
    pub energy_shield: i64,
    pub spirit: i64,
    pub ehp: i64,
    pub resistances: Resistances,
}

impl PobStats {
    pub fn formatted_dps(self) -> String {
        assert!(self.dps >= 0.0, "dps is never negative");
        format_count(self.dps)
    }
}

/// Formats a non-negative count with a `K` or `M` suffix.
pub fn format_count(value: f64) -> String {
    assert!(value.is_finite(), "a count is finite");
    assert!(value >= 0.0, "a count is never negative");
    if value >= 1_000_000.0 {
        format!("{:.2}M", value / 1_000_000.0)
    } else if value >= 1_000.0 {
        format!("{:.1}K", value / 1_000.0)
    } else {
        format!("{value:.0}")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuildVariant {
    pub name: String,
    pub class: String,
    pub level: u8,
    pub items: Vec<BuildItem>,
    pub skills: Vec<SkillSummary>,
    pub passives: Vec<PassiveNode>,
    pub stats: PobStats,
    pub comparison: Option<ComparisonSummary>,
}

impl BuildVariant {
    pub fn new(name: &str, class: &str, level: u8) -> Self {
        assert!(!name.is_empty(), "a build needs a name");
        assert!(
            (1..=100).contains(&level),
            "a character level is out of range"
        );
        Self {
            name: clamp_text(name, MAX_TITLE_CHARS),
            class: clamp_text(class, MAX_TITLE_CHARS),
            level,
            items: Vec::new(),
            skills: Vec::new(),
            passives: Vec::new(),
            stats: PobStats::default(),
            comparison: None,
        }
    }

    pub fn push_item(&mut self, item: BuildItem) {
        push_bounded(&mut self.items, item, MAX_ITEMS);
    }

    pub fn push_skill(&mut self, skill: SkillSummary) {
        push_bounded(&mut self.skills, skill, MAX_SKILLS);
    }

    pub fn push_passive(&mut self, node: PassiveNode) {
        push_bounded(&mut self.passives, node, MAX_PASSIVES);
    }

    pub fn allocated_count(&self) -> usize {
        self.passives.iter().filter(|node| node.allocated).count()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalChange {
    pub slot: String,
    pub item: String,
}

impl LocalChange {
    pub fn new(slot: &str, item: &str) -> Self {
        assert!(!slot.is_empty(), "a local change needs a slot");
        assert!(!item.is_empty(), "a local change needs an item");
        Self {
            slot: clamp_text(slot, MAX_TITLE_CHARS),
            item: clamp_text(item, MAX_TITLE_CHARS),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaperdollState {
    pub selected_slot: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkillsState {
    pub selected: Option<u16>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeState {
    pub selected: Vec<u16>,
    pub search: String,
}

impl TreeState {
    pub fn select(&mut self, id: u16) {
        if self.selected.contains(&id) {
            self.selected.retain(|node| *node != id);
        } else {
            push_bounded(&mut self.selected, id, MAX_SELECTED_NODES);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BuildMemory {
    pub notes: Vec<String>,
}

impl BuildMemory {
    pub fn push_note(&mut self, note: &str) {
        push_bounded(
            &mut self.notes,
            clamp_text(note, MAX_NOTICE_CHARS),
            MAX_MEMORY_NOTES,
        );
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuildState {
    pub tab: WorkspaceTab,
    pub variants: Vec<String>,
    pub active_variant: Option<BuildVariant>,
    pub local_changes: Vec<LocalChange>,
    pub undoing: bool,
    pub paperdoll: PaperdollState,
    pub skills: SkillsState,
    pub tree: TreeState,
    pub memory: BuildMemory,
}

impl Default for BuildState {
    fn default() -> Self {
        Self {
            tab: WorkspaceTab::Equipment,
            variants: Vec::new(),
            active_variant: None,
            local_changes: Vec::new(),
            undoing: false,
            paperdoll: PaperdollState::default(),
            skills: SkillsState::default(),
            tree: TreeState::default(),
            memory: BuildMemory::default(),
        }
    }
}

impl BuildState {
    pub fn has_build(&self) -> bool {
        self.active_variant.is_some()
    }

    pub fn item_count(&self) -> usize {
        self.active_variant
            .as_ref()
            .map_or(0, |variant| variant.items.len())
    }

    pub fn skill_count(&self) -> usize {
        self.active_variant
            .as_ref()
            .map_or(0, |variant| variant.skills.len())
    }

    pub fn passive_count(&self) -> usize {
        self.active_variant
            .as_ref()
            .map_or(0, |variant| variant.allocated_count())
    }

    pub fn sample() -> Self {
        let mut variant = BuildVariant::new("Stormweaver Archmage", "Sorceress", 92);
        variant.push_item(BuildItem::new("Ring 1", "Sapphire Ring", Rarity::Rare));
        variant.push_item(BuildItem::new("Weapon", "Omen Wand", Rarity::Unique));
        variant.push_item(BuildItem::new(
            "Helmet",
            "Expert Plumed Crown",
            Rarity::Rare,
        ));
        let mut spark = SkillSummary::new("Spark", 20);
        spark.push_support("Pierce");
        spark.push_support("Unleash");
        variant.push_skill(spark);
        variant.push_skill(SkillSummary::new("Orb of Storms", 19));
        variant.push_passive(PassiveNode::new(101, "Mind over Matter", true));
        variant.push_passive(PassiveNode::new(205, "Heart of Thunder", true));
        variant.push_passive(PassiveNode::new(309, "Eldritch Battery", false));
        variant.stats = PobStats {
            dps: 1_248_320.0,
            life: 4_210,
            energy_shield: 1_830,
            spirit: 210,
            ehp: 12_400,
            resistances: Resistances {
                fire: 76,
                cold: 75,
                lightning: 64,
                chaos: -12,
            },
        };
        variant.comparison = Some(
            ComparisonSummary::new(
                ComparisonVerdict::Sidegrade,
                "Weapon",
                "Profane Wand of the Storm",
                "More spell damage, lower cast speed.",
            )
            .with_dps_percent(4.5),
        );
        let mut tree = TreeState::default();
        tree.select(101);
        tree.select(205);
        tree.select(309);
        let mut memory = BuildMemory::default();
        memory.push_note("Mana stacker: keep clarity and arcane surge.");
        Self {
            variants: vec![
                "Stormweaver Archmage".to_owned(),
                "Lightning Arrow Ranger".to_owned(),
            ],
            active_variant: Some(variant),
            local_changes: vec![LocalChange::new("Ring 1", "Sapphire Ring")],
            tree,
            memory,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modal {
    BuildMemory,
    ItemPaste,
    Settings,
    OverlaySettings,
}

impl Modal {
    pub const ALL: [Modal; 4] = [
        Self::BuildMemory,
        Self::ItemPaste,
        Self::Settings,
        Self::OverlaySettings,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::BuildMemory => "modal-build-memory",
            Self::ItemPaste => "modal-item-paste",
            Self::Settings => "modal-settings",
            Self::OverlaySettings => "modal-overlay-settings",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::BuildMemory => "Build Memory",
            Self::ItemPaste => "Paste Item",
            Self::Settings => "Settings",
            Self::OverlaySettings => "Overlay Settings",
        }
    }

    /// Key of the control that opened this modal, for focus return.
    pub fn trigger_key(self) -> &'static str {
        match self {
            Self::BuildMemory => "memory-button",
            Self::ItemPaste => "paste-button",
            Self::Settings => "settings-button",
            Self::OverlaySettings => "overlay-button",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModalsState {
    pub open: Option<Modal>,
}

impl ModalsState {
    pub fn toggle(&mut self, modal: Modal) {
        self.open = if self.open == Some(modal) {
            None
        } else {
            Some(modal)
        };
    }

    pub fn close(&mut self) {
        self.open = None;
    }

    pub fn is_open(&self, modal: Modal) -> bool {
        self.open == Some(modal)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlayMode {
    #[default]
    Hidden,
    Mini,
    Compare,
    Drawer,
}

impl OverlayMode {
    pub const ALL: [OverlayMode; 4] = [Self::Hidden, Self::Mini, Self::Compare, Self::Drawer];

    pub fn label(self) -> &'static str {
        match self {
            Self::Hidden => "Hidden",
            Self::Mini => "Mini",
            Self::Compare => "Compare",
            Self::Drawer => "Drawer",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Hidden => Self::Mini,
            Self::Mini => Self::Compare,
            Self::Compare => Self::Drawer,
            Self::Drawer => Self::Hidden,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlayTab {
    #[default]
    Compare,
    Drawer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlayPrefs {
    pub click_through: bool,
    pub opacity_percent: u8,
    pub hotkey: String,
}

impl Default for OverlayPrefs {
    fn default() -> Self {
        Self {
            click_through: true,
            opacity_percent: 85,
            hotkey: "\"".to_owned(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OverlayState {
    pub mode: OverlayMode,
    pub tab: OverlayTab,
    pub prefs: OverlayPrefs,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConnectionStatus {
    #[default]
    Offline,
    Connecting,
    Online,
}

impl ConnectionStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Offline => "Offline",
            Self::Connecting => "Connecting",
            Self::Online => "Online",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusState {
    pub connection: ConnectionStatus,
    pub notice: Option<String>,
    pub error: Option<String>,
}

/// Notice shown when a session refresh lands. `apply_ui_event` compares it to detect change.
pub const SESSION_REFRESH_NOTICE: &str = "Session list refreshed";

impl StatusState {
    pub fn notice(&mut self, text: &str) {
        self.error = None;
        self.notice = Some(clamp_text(text, MAX_NOTICE_CHARS));
    }

    pub fn error(&mut self, text: &str) {
        self.notice = None;
        self.error = Some(clamp_text(text, MAX_NOTICE_CHARS));
    }

    pub fn clear(&mut self) {
        self.notice = None;
        self.error = None;
    }
}

#[derive(Clone, Default)]
pub struct ImportState {
    pub url: TextEdit,
    pub loading: bool,
    pub error: Option<String>,
}

pub struct AppState {
    pub sidebar_open: bool,
    pub build_stage_open: bool,
    pub import: ImportState,
    pub sessions: SessionsState,
    pub chat: ChatState,
    pub build: BuildState,
    pub modals: ModalsState,
    pub overlay: OverlayState,
    pub status: StatusState,
    pub bridge: Bridge,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            sidebar_open: true,
            build_stage_open: true,
            import: ImportState::default(),
            sessions: SessionsState::default(),
            chat: ChatState::default(),
            build: BuildState::default(),
            modals: ModalsState::default(),
            overlay: OverlayState::default(),
            status: StatusState::default(),
            bridge: Bridge::default(),
        }
    }
}

impl AppState {
    /// State for the real app: the bridge can deliver through the app handle.
    pub fn with_handle(handle: AppHandle<AppState>) -> Self {
        let mut state = Self::default();
        state.bridge.attach(handle);
        state
    }

    pub fn sample() -> Self {
        let overlay = OverlayState {
            mode: OverlayMode::Mini,
            ..OverlayState::default()
        };
        let mut status = StatusState {
            connection: ConnectionStatus::Online,
            ..StatusState::default()
        };
        status.notice("PoB2 build loaded");
        Self {
            sessions: SessionsState::sample(),
            chat: ChatState::sample(),
            build: BuildState::sample(),
            overlay,
            status,
            ..Self::default()
        }
    }

    pub fn select_session(&mut self, id: u64) {
        if !self.sessions.select(id) {
            self.status.error("That session no longer exists");
        }
    }

    pub fn delete_session(&mut self, id: u64) {
        if self.sessions.delete(id) {
            self.status.notice("Session deleted");
        }
    }

    pub fn toggle_env(&mut self, index: usize) {
        if let Some(group) = self.sessions.groups.get_mut(index) {
            group.collapsed = !group.collapsed;
        }
    }

    pub fn new_chat(&mut self) {
        // The default state starts next_id at zero; ids start at one.
        let id = self.sessions.next_id.max(1);
        self.sessions.next_id = id.wrapping_add(1).max(1);
        if let Some(group) = self
            .sessions
            .groups
            .iter_mut()
            .find(|group| group.key == "general")
        {
            group.push_session(SessionSummary::new(id, "New chat", ""));
        } else {
            let mut general = EnvGroup::new("general", "General", false);
            general.push_session(SessionSummary::new(id, "New chat", ""));
            push_bounded(&mut self.sessions.groups, general, MAX_ENV_GROUPS);
        }
        self.sessions.active_session = Some(id);
        debug_assert!(self.sessions.find(id).is_some(), "a new chat is listed");
        self.chat = ChatState::default();
        self.status.notice("New chat started");
    }

    pub fn toggle_sidebar(&mut self) {
        self.sidebar_open = !self.sidebar_open;
    }

    pub fn toggle_build_stage(&mut self) {
        self.build_stage_open = !self.build_stage_open;
    }

    pub fn toggle_modal(&mut self, modal: Modal) {
        self.modals.toggle(modal);
    }

    pub fn cycle_overlay(&mut self) {
        self.overlay.mode = self.overlay.mode.next();
        self.status
            .notice(&format!("Overlay: {}", self.overlay.mode.label()));
    }

    pub fn submit_import(&mut self) {
        let url = self.import.url.text.trim().to_owned();
        if url.is_empty() {
            self.status.error("Paste a build URL or share code first");
            return;
        }
        self.import.loading = true;
        self.import.url.replace_text("");
        self.status
            .notice("Import requested; the backend bridge arrives in a later task");
    }

    pub fn refresh_pob(&mut self) {
        self.status.connection = ConnectionStatus::Connecting;
        self.status.notice("Reading the latest PoB2 save…");
        self.bridge.request_sessions();
    }

    pub fn refresh_sessions(&mut self) {
        self.status.connection = ConnectionStatus::Connecting;
        self.status.notice("Refreshing the session list…");
        self.bridge.request_sessions();
    }

    pub fn undo_equipped(&mut self) {
        if self.build.local_changes.is_empty() {
            return;
        }
        self.build.local_changes.clear();
        self.status.notice("Equipped changes discarded");
    }

    pub fn send_message(&mut self, tx: &mut rune::Tx) -> bool {
        let prompt = self.chat.composer.text.trim().to_owned();
        if prompt.is_empty() {
            return false;
        }
        let prompt = clamp_text(&prompt, MAX_PROMPT_CHARS);
        self.chat.composer.replace_text("");
        self.chat.push_user(&prompt);
        let message_id = self.chat.push_assistant();
        if let Err(error) = self.bridge.start_reply(&prompt, message_id) {
            self.chat.fail(message_id, &error);
            self.status.error(&error);
        }
        tx.scroll_into_view("chat-messages");
        tx.instant();
        true
    }

    pub fn stop_reply(&mut self) {
        self.bridge.cancel_reply();
        if let Some(id) = self.chat.streaming() {
            self.chat.finish(id);
        }
        self.status.notice("Reply stopped");
    }

    /// Applies one fenced worker event; true when the view changed.
    pub fn apply_ui_event(&mut self, event: crate::bridge::UiEvent) -> bool {
        use crate::bridge::UiEvent;
        match event {
            UiEvent::Token { message_id, token } => {
                let changed = self.chat.append_token(message_id, &token);
                debug_assert!(
                    !changed
                        || self
                            .chat
                            .messages
                            .iter()
                            .any(|m| m.id == message_id && m.streaming),
                    "an applied token leaves its message streaming"
                );
                changed
            }
            UiEvent::ReplyDone { message_id } => self.chat.finish(message_id),
            UiEvent::Sessions(groups) => {
                let groups_changed = self.sessions.replace(groups);
                // The refresh also moves the connection and the notice, and both are visible.
                let status_changed = self.status.connection != ConnectionStatus::Online
                    || self.status.notice.as_deref() != Some(SESSION_REFRESH_NOTICE)
                    || self.status.error.is_some();
                self.status.connection = ConnectionStatus::Online;
                self.status.notice(SESSION_REFRESH_NOTICE);
                debug_assert_eq!(self.status.connection, ConnectionStatus::Online);
                groups_changed || status_changed
            }
        }
    }

    /// Drains the bridge for one frame; true when any event changed the view.
    pub fn poll_bridge(&mut self) -> bool {
        let generation = self.bridge.generation();
        let events = self.bridge.drain();
        let mut changed = false;
        for event in events {
            changed |= self.apply_ui_event(event);
        }
        debug_assert_eq!(
            self.bridge.generation(),
            generation,
            "applying events never moves the fence"
        );
        changed
    }
}

/// Default snapshot scene: no session, no build.
pub fn scene_empty(state: &mut AppState) {
    *state = AppState::default();
}

/// Populated snapshot scene: a session, a build, skills, messages and tree nodes.
pub fn scene_sample(state: &mut AppState) {
    *state = AppState::sample();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_bounded_drops_the_oldest_entry_at_the_cap() {
        let mut items = vec![1, 2];
        push_bounded(&mut items, 3, 2);
        assert_eq!(items, vec![2, 3]);
        push_bounded(&mut items, 4, 2);
        assert_eq!(items, vec![3, 4]);
    }

    #[test]
    #[should_panic(expected = "positive bound")]
    fn push_bounded_rejects_a_zero_bound() {
        push_bounded(&mut Vec::<u8>::new(), 1, 0);
    }

    #[test]
    fn clamp_text_keeps_short_text_and_cuts_long_text() {
        assert_eq!(clamp_text("short", 10), "short");
        let long = "a".repeat(50);
        let cut = clamp_text(&long, 10);
        assert_eq!(cut.chars().count(), 10);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn clamp_text_counts_characters_not_bytes() {
        let turkish = "İı şğçöü";
        assert_eq!(clamp_text(turkish, 8), turkish);
        assert_eq!(clamp_text(turkish, 3).chars().count(), 3);
    }

    #[test]
    fn sessions_select_and_delete_keep_bounds() {
        let mut sessions = SessionsState::sample();
        assert!(sessions.select(2));
        assert_eq!(sessions.active_session, Some(2));
        assert!(!sessions.select(999), "unknown ids are rejected");
        assert!(sessions.delete(2));
        assert!(!sessions.delete(2), "a second delete finds nothing");
        assert_ne!(sessions.active_session, Some(2));
    }

    #[test]
    fn replacing_sessions_never_clears_on_empty_and_keeps_selection() {
        let mut sessions = SessionsState::sample();
        sessions.active_session = Some(3);
        assert!(!sessions.replace(Vec::new()));
        assert_eq!(sessions.groups.len(), 3);
        let groups = worker_env_groups();
        sessions.replace(groups);
        assert_eq!(sessions.active_session, Some(3));
    }

    #[test]
    fn chat_tokens_stop_at_the_message_cap() {
        let mut chat = ChatState::default();
        let id = chat.push_assistant();
        let token = "x".repeat(MAX_TOKEN_CHARS);
        while chat.append_token(id, &token) {}
        let message = chat.messages.iter().find(|m| m.id == id).expect("message");
        assert!(message.content.chars().count() <= MAX_MESSAGE_CHARS);
        assert!(!message.streaming);
    }

    #[test]
    fn chat_rejects_tokens_for_unknown_messages() {
        let mut chat = ChatState::default();
        assert!(!chat.append_token(42, "hello"));
        assert!(!chat.finish(42));
    }

    #[test]
    #[should_panic(expected = "exceeds the bound")]
    fn chat_rejects_an_oversized_token() {
        let mut chat = ChatState::default();
        let _ = chat.push_assistant();
        chat.append_token(1, &"x".repeat(MAX_TOKEN_CHARS + 1));
    }

    #[test]
    fn messages_and_comparisons_are_bounded() {
        let mut message = ChatMessage::assistant(1);
        for index in 0..10 {
            message.push_status(&format!("status {index}"));
            message.push_comparison(ComparisonSummary::new(
                ComparisonVerdict::Inspect,
                "Ring",
                "A ring",
                "No change.",
            ));
        }
        assert_eq!(message.statuses.len(), MAX_STATUSES);
        assert_eq!(message.comparisons.len(), MAX_COMPARISONS);
    }

    #[test]
    fn sample_scene_is_populated_and_bounded() {
        let state = AppState::sample();
        assert!(state.build.has_build());
        assert!(state.build.local_changes.len() <= MAX_LOCAL_CHANGES);
        assert!(state.chat.messages.len() <= MAX_MESSAGES);
        assert!(state.sessions.groups.len() <= MAX_ENV_GROUPS);
        assert!(state.build.tree.selected.len() <= MAX_SELECTED_NODES);
        let variant = state.build.active_variant.expect("sample build");
        assert!(variant.items.len() <= MAX_ITEMS);
        assert!(variant.skills.len() <= MAX_SKILLS);
        assert!(variant.passives.len() <= MAX_PASSIVES);
    }

    #[test]
    fn empty_scene_has_no_session_or_build() {
        let mut state = AppState::sample();
        scene_empty(&mut state);
        assert!(state.sessions.groups.is_empty());
        assert!(!state.build.has_build());
        assert!(state.chat.messages.is_empty());
    }

    #[test]
    fn format_count_switches_suffixes_at_the_boundary() {
        assert_eq!(format_count(999.0), "999");
        assert_eq!(format_count(1_000.0), "1.0K");
        assert_eq!(format_count(999_999.0), "1000.0K");
        assert_eq!(format_count(1_000_000.0), "1.00M");
        assert_eq!(format_count(1_248_320.0), "1.25M");
    }

    #[test]
    #[should_panic(expected = "never negative")]
    fn format_count_rejects_negative_values() {
        let _ = format_count(-1.0);
    }

    #[test]
    fn tree_selection_toggles_and_stays_bounded() {
        let mut tree = TreeState::default();
        tree.select(7);
        assert_eq!(tree.selected, vec![7]);
        tree.select(7);
        assert!(tree.selected.is_empty());
        for id in 1..=(MAX_SELECTED_NODES as u16 + 10) {
            tree.select(id);
        }
        assert_eq!(tree.selected.len(), MAX_SELECTED_NODES);
    }

    #[test]
    fn new_chat_from_the_default_state_starts_at_id_one() {
        let mut state = AppState::default();
        assert_eq!(
            state.sessions.next_id, 0,
            "the derived default starts at zero"
        );
        state.new_chat();
        assert_eq!(state.sessions.active_session, Some(1));
        assert!(state.sessions.find(1).is_some());
        assert_eq!(state.sessions.groups.len(), 1);
        state.new_chat();
        assert_eq!(state.sessions.active_session, Some(2));
        assert!(state.sessions.find(2).is_some());
    }

    #[test]
    fn sessions_event_reports_status_changes_not_only_group_changes() {
        use crate::bridge::UiEvent;
        let mut state = AppState::default();
        state.sessions.replace(worker_env_groups());
        state.sessions.active_session = Some(3);
        state.status.connection = ConnectionStatus::Offline;
        state.status.notice = None;
        assert!(
            state.apply_ui_event(UiEvent::Sessions(worker_env_groups())),
            "a connection change is visible even when the groups match"
        );
        assert_eq!(state.status.connection, ConnectionStatus::Online);
        assert_eq!(state.status.notice.as_deref(), Some(SESSION_REFRESH_NOTICE));
        assert!(
            !state.apply_ui_event(UiEvent::Sessions(worker_env_groups())),
            "an identical event changes nothing"
        );
    }
}
