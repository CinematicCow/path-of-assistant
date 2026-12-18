//! Port of `backend/tests/test_cli_fallback.py` plus quota and plan edges.

use poa_agent::providers::{
    Attempt, CliProvider, DEFAULT_QUOTA_COOLDOWN_SECONDS, MAX_QUOTA_COOLDOWN_SECONDS, ModelMode,
    PlanInput, ProviderModels, QuotaCooldowns, StreamEvent, TurnFailureAction, failure_action,
    fallback_cli_provider, format_duration, is_quota_error, plan_cli_attempts,
    quota_cooldown_seconds, route_reason_for,
};

const QUOTA_MSG: &str = "Individual quota reached. Please upgrade your subscription to increase \
your limits. Resets in 62h52m14s.";

fn models(provider: CliProvider) -> ProviderModels {
    provider.models()
}

fn no_cooldown(_provider: CliProvider, _model: &str) -> f64 {
    0.0
}

fn all_present(bin: &str) -> Option<String> {
    Some(format!("/bin/{bin}"))
}

fn plan(
    primary: CliProvider,
    fallback: Option<CliProvider>,
    cooldown_left: &dyn Fn(CliProvider, &str) -> f64,
    bin_lookup: &dyn Fn(&str) -> Option<String>,
) -> poa_agent::providers::Plan {
    plan_cli_attempts(&PlanInput {
        primary,
        fallback,
        mode: ModelMode::Auto,
        sources_mode: "wiki_only",
        pasted_item_count: 0,
        models: &models,
        bin_lookup,
        cooldown_left,
    })
}

fn attempt(provider: CliProvider) -> Attempt {
    Attempt {
        provider,
        cli_bin: provider.defaults().bin.to_string(),
        bin_path: Some(format!("/bin/{}", provider.defaults().bin)),
        model: provider.models().auto,
        route_reason: "Auto (Balanced)".to_string(),
    }
}

fn providers_of(plan: &poa_agent::providers::Plan) -> Vec<CliProvider> {
    plan.attempts
        .iter()
        .map(|attempt| attempt.provider)
        .collect()
}

#[test]
fn quota_detection_and_reset_parsing() {
    assert!(is_quota_error(Some(QUOTA_MSG)));
    assert!(is_quota_error(Some("RESOURCE_EXHAUSTED (code 429)")));
    assert!(is_quota_error(Some("You've hit your usage limit")));
    assert!(!is_quota_error(Some("connection reset")));
    assert!(!is_quota_error(None));
    assert!(!is_quota_error(Some("")));
    assert!(is_quota_error(Some("rate-limit hit")));
    assert!(is_quota_error(Some("RATELIMIT")));
    assert!(is_quota_error(Some("rate_limit exceeded")));
    assert!(is_quota_error(Some("error 429")));
    assert!(!is_quota_error(Some("error 4290")));
    assert!(is_quota_error(Some("Too Many Requests")));
    assert!(is_quota_error(Some("You are out of credits")));
    assert!(is_quota_error(Some("daily limit reached")));

    assert_eq!(
        quota_cooldown_seconds(Some(QUOTA_MSG)),
        62 * 3600 + 52 * 60 + 14
    );
    assert_eq!(quota_cooldown_seconds(Some("Resets in 45m")), 45 * 60);
    assert_eq!(
        quota_cooldown_seconds(Some("quota reached")),
        DEFAULT_QUOTA_COOLDOWN_SECONDS
    );
    assert_eq!(
        quota_cooldown_seconds(Some("Resets in 900h")),
        MAX_QUOTA_COOLDOWN_SECONDS
    );
    assert_eq!(
        quota_cooldown_seconds(Some("Resets in 0s")),
        DEFAULT_QUOTA_COOLDOWN_SECONDS
    );
    assert_eq!(quota_cooldown_seconds(None), DEFAULT_QUOTA_COOLDOWN_SECONDS);
}

#[test]
fn format_duration_matches_the_original() {
    assert_eq!(
        format_duration(62.0 * 3600.0 + 52.0 * 60.0 + 14.0),
        "62h52m"
    );
    assert_eq!(format_duration(45.0 * 60.0), "45m");
    assert_eq!(format_duration(30.0), "1m");
    assert_eq!(format_duration(0.0), "1m");
    assert_eq!(format_duration(3599.0), "59m");
    assert_eq!(format_duration(3600.0), "1h00m");
}

#[test]
#[should_panic(expected = "duration must not be negative")]
fn format_duration_rejects_negative_seconds() {
    let _ = format_duration(-1.0);
}

#[test]
fn cooldowns_are_per_model() {
    let mut cooldowns = QuotaCooldowns::new();
    assert!(cooldowns.is_empty());
    cooldowns.mark(CliProvider::Agy, "auto-model", Some(QUOTA_MSG), 1000.0);
    assert_eq!(cooldowns.len(), 1);
    let left = cooldowns.left(CliProvider::Agy, "auto-model", 1000.0);
    assert_eq!(left, (62 * 3600 + 52 * 60 + 14) as f64);
    assert_eq!(cooldowns.left(CliProvider::Agy, "fast-model", 1000.0), 0.0);
    assert_eq!(
        cooldowns.left(CliProvider::Claude, "auto-model", 1000.0),
        0.0
    );
    let after = cooldowns.left(CliProvider::Agy, "auto-model", 1000.0 + left);
    assert!(after.abs() < f64::EPSILON);
    cooldowns.mark(CliProvider::Agy, "auto-model", Some("quota"), 2000.0);
    assert_eq!(cooldowns.len(), 1);
    assert_eq!(
        cooldowns.left(CliProvider::Agy, "auto-model", 2000.0),
        DEFAULT_QUOTA_COOLDOWN_SECONDS as f64
    );
    cooldowns.clear();
    assert!(cooldowns.is_empty());
}

#[test]
fn cooldown_list_is_bounded() {
    let mut cooldowns = QuotaCooldowns::new();
    for index in 0..200 {
        cooldowns.mark(
            CliProvider::Agy,
            &format!("m{index}"),
            Some("quota"),
            index as f64,
        );
    }
    assert!(cooldowns.len() <= 64);
    assert!(cooldowns.left(CliProvider::Agy, "m199", 199.0) > 0.0);
    assert_eq!(cooldowns.left(CliProvider::Agy, "m0", 199.0), 0.0);
}

#[test]
fn plan_orders_primary_then_fallback() {
    let plan = plan(
        CliProvider::Agy,
        Some(CliProvider::Claude),
        &no_cooldown,
        &all_present,
    );
    assert_eq!(
        providers_of(&plan),
        vec![CliProvider::Agy, CliProvider::Claude]
    );
    assert!(plan.notes.is_empty());
    assert_eq!(plan.attempts[0].cli_bin, "agy");
    assert_eq!(plan.attempts[1].cli_bin, "claude");
    assert_eq!(plan.attempts[1].model, "sonnet");
    assert_eq!(plan.attempts[0].route_reason, "Auto (Balanced)");
    assert_eq!(plan.first(), Some(&plan.attempts[0]));
}

#[test]
fn plan_skips_primary_on_quota_cooldown_with_a_note() {
    let cooldown = |_provider: CliProvider, _model: &str| 62.0 * 3600.0 + 52.0 * 60.0 + 14.0;
    let plan = plan(
        CliProvider::Agy,
        Some(CliProvider::Claude),
        &cooldown,
        &all_present,
    );
    assert_eq!(providers_of(&plan), vec![CliProvider::Claude]);
    assert_eq!(
        plan.notes,
        vec!["agy quota for gemini-4-neon-medium resets in 62h52m — using claude CLI".to_string()]
    );
}

#[test]
fn plan_missing_primary_binary_uses_the_fallback() {
    let lookup = |bin: &str| {
        if bin == "agy" {
            None
        } else {
            Some(format!("/bin/{bin}"))
        }
    };
    let plan = plan(
        CliProvider::Agy,
        Some(CliProvider::Claude),
        &no_cooldown,
        &lookup,
    );
    assert_eq!(providers_of(&plan), vec![CliProvider::Claude]);
    assert_eq!(
        plan.notes,
        vec!["`agy` CLI not found — using claude CLI".to_string()]
    );
}

#[test]
fn plan_keeps_the_primary_when_the_fallback_binary_is_missing() {
    let lookup = |bin: &str| {
        if bin == "claude" {
            None
        } else {
            Some(format!("/bin/{bin}"))
        }
    };
    let cooldown = |_provider: CliProvider, _model: &str| 100.0;
    let plan = plan(
        CliProvider::Agy,
        Some(CliProvider::Claude),
        &cooldown,
        &lookup,
    );
    assert_eq!(providers_of(&plan), vec![CliProvider::Agy]);
    assert!(plan.notes.is_empty());
}

#[test]
fn plan_without_fallback_returns_only_usable_binaries() {
    let present = plan(CliProvider::Agy, None, &no_cooldown, &all_present);
    assert_eq!(providers_of(&present), vec![CliProvider::Agy]);
    assert!(present.notes.is_empty());
    let missing = plan(CliProvider::Agy, None, &no_cooldown, &|_: &str| None);
    assert!(missing.attempts.is_empty());
    assert!(missing.notes.is_empty());
}

#[test]
fn plan_treats_an_empty_bin_path_as_missing() {
    let empty = |_: &str| Some(String::new());
    let alone = plan(CliProvider::Agy, None, &no_cooldown, &empty);
    assert!(alone.attempts.is_empty());
    let with_fallback = plan(
        CliProvider::Agy,
        Some(CliProvider::Claude),
        &no_cooldown,
        &empty,
    );
    assert!(with_fallback.attempts.is_empty());
    assert_eq!(
        with_fallback.notes,
        vec!["`agy` CLI not found — using claude CLI".to_string()]
    );
}

#[test]
fn plan_selects_models_per_provider_and_mode() {
    let fast = plan_cli_attempts(&PlanInput {
        primary: CliProvider::Agy,
        fallback: Some(CliProvider::Claude),
        mode: ModelMode::Fast,
        sources_mode: "wiki_only",
        pasted_item_count: 0,
        models: &models,
        bin_lookup: &all_present,
        cooldown_left: &no_cooldown,
    });
    assert_eq!(fast.attempts[0].model, "gemini-4-neon-low");
    assert_eq!(fast.attempts[1].model, "haiku");
    assert_eq!(fast.attempts[0].route_reason, "Fast");

    let deep = plan_cli_attempts(&PlanInput {
        primary: CliProvider::Agy,
        fallback: None,
        mode: ModelMode::Auto,
        sources_mode: "full",
        pasted_item_count: 0,
        models: &models,
        bin_lookup: &all_present,
        cooldown_left: &no_cooldown,
    });
    assert_eq!(deep.attempts[0].model, "gemini-4-neon-high");
    assert_eq!(deep.attempts[0].route_reason, "Auto (Deep)");
}

#[test]
#[should_panic(expected = "fallback must differ")]
fn plan_rejects_a_fallback_equal_to_the_primary() {
    let _ = plan(
        CliProvider::Agy,
        Some(CliProvider::Agy),
        &no_cooldown,
        &all_present,
    );
}

#[test]
fn fallback_setting_ignores_same_or_unknown_provider() {
    assert_eq!(
        fallback_cli_provider(CliProvider::Agy, "claude"),
        Some(CliProvider::Claude)
    );
    assert_eq!(fallback_cli_provider(CliProvider::Agy, "agy"), None);
    assert_eq!(fallback_cli_provider(CliProvider::Agy, "nope"), None);
    assert_eq!(
        fallback_cli_provider(CliProvider::Agy, " Claude "),
        Some(CliProvider::Claude)
    );
    assert_eq!(fallback_cli_provider(CliProvider::Agy, ""), None);
}

#[test]
fn failure_action_falls_back_only_before_text_streamed() {
    let attempts = [attempt(CliProvider::Agy), attempt(CliProvider::Claude)];
    assert_eq!(
        failure_action(&attempts, 0, QUOTA_MSG, false),
        TurnFailureAction::Fallback {
            next_provider: CliProvider::Claude,
            status: StreamEvent::Status {
                tool: "claude".to_string(),
                label: "agy quota reached — answering with claude CLI instead...".to_string(),
            },
            quota: true,
        }
    );
    assert_eq!(
        failure_action(&attempts, 0, "connection reset", false),
        TurnFailureAction::Fallback {
            next_provider: CliProvider::Claude,
            status: StreamEvent::Status {
                tool: "claude".to_string(),
                label: "agy failed — answering with claude CLI instead...".to_string(),
            },
            quota: false,
        }
    );
    assert_eq!(
        failure_action(&attempts, 0, "connection reset", true),
        TurnFailureAction::ShowError {
            message: "connection reset".to_string(),
        }
    );
    assert_eq!(
        failure_action(&attempts, 1, "connection reset", false),
        TurnFailureAction::ShowError {
            message: "connection reset".to_string(),
        }
    );
}

#[test]
#[should_panic(expected = "attempt index out of range")]
fn failure_action_rejects_an_index_past_the_plan() {
    let attempts = [attempt(CliProvider::Agy)];
    let _ = failure_action(&attempts, 1, "boom", false);
}

#[test]
fn quota_failure_cools_the_model_then_the_next_plan_skips_it() {
    let mut cooldowns = QuotaCooldowns::new();
    let now = 1000.0;
    let first = plan(
        CliProvider::Agy,
        Some(CliProvider::Claude),
        &no_cooldown,
        &all_present,
    );
    assert_eq!(
        providers_of(&first),
        vec![CliProvider::Agy, CliProvider::Claude]
    );
    let action = failure_action(&first.attempts, 0, QUOTA_MSG, false);
    assert!(matches!(
        action,
        TurnFailureAction::Fallback { quota: true, .. }
    ));
    cooldowns.mark(
        CliProvider::Agy,
        &first.attempts[0].model,
        Some(QUOTA_MSG),
        now,
    );
    let cooldown_left = |provider: CliProvider, model: &str| cooldowns.left(provider, model, now);
    let second = plan(
        CliProvider::Agy,
        Some(CliProvider::Claude),
        &cooldown_left,
        &all_present,
    );
    assert_eq!(providers_of(&second), vec![CliProvider::Claude]);
    assert!(second.notes[0].contains("resets in 62h52m"));
}

#[test]
fn route_reason_marks_the_fallback() {
    let attempts = [attempt(CliProvider::Agy), attempt(CliProvider::Claude)];
    assert_eq!(
        route_reason_for(&attempts[0], CliProvider::Agy),
        "Auto (Balanced)"
    );
    assert_eq!(
        route_reason_for(&attempts[1], CliProvider::Agy),
        "Auto (Balanced) · fallback"
    );
}
