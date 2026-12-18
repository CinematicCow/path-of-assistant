//! Attempt planning: primary CLI first, fallback second, skips explained.

use super::events::StreamEvent;
use super::provider::{CliProvider, ModelMode, ProviderModels, display_model, select_model};
use super::quota::{format_duration, is_quota_error};

/// Look up a binary on PATH. Returns its full path, like `shutil.which`.
pub type BinLookup<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Seconds a (provider, model) pair is still cooling down.
pub type CooldownLeft<'a> = &'a dyn Fn(CliProvider, &str) -> f64;

/// The configured models for one provider.
pub type ModelsFor<'a> = &'a dyn Fn(CliProvider) -> ProviderModels;

/// One CLI the turn may run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Attempt {
    pub provider: CliProvider,
    pub cli_bin: String,
    pub bin_path: Option<String>,
    pub model: String,
    pub route_reason: String,
}

impl Attempt {
    /// The model name for the UI.
    pub fn display_model(&self) -> String {
        display_model(self.provider, &self.model)
    }
}

/// Ordered attempts and the notes that explain a skip.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Plan {
    pub attempts: Vec<Attempt>,
    pub notes: Vec<String>,
}

impl Plan {
    /// The first attempt, when any CLI is usable.
    pub fn first(&self) -> Option<&Attempt> {
        self.attempts.first()
    }
}

/// Inputs for one plan. All clocks and lookups are injected for tests.
pub struct PlanInput<'a> {
    pub primary: CliProvider,
    pub fallback: Option<CliProvider>,
    pub mode: ModelMode,
    pub sources_mode: &'a str,
    pub pasted_item_count: usize,
    pub models: ModelsFor<'a>,
    pub bin_lookup: BinLookup<'a>,
    pub cooldown_left: CooldownLeft<'a>,
}

/// Order the CLIs to try.
///
/// The primary is skipped, not removed, while its model cools down after a
/// quota error or its binary is missing, as long as the fallback can answer.
pub fn plan_cli_attempts(input: &PlanInput<'_>) -> Plan {
    assert_ne!(
        input.fallback,
        Some(input.primary),
        "fallback must differ from the primary provider"
    );
    let mut attempts: Vec<Attempt> = Vec::with_capacity(2);
    attempts.push(build_attempt(input, input.primary));
    if let Some(fallback) = input.fallback {
        attempts.push(build_attempt(input, fallback));
    }
    debug_assert!(!attempts.is_empty());
    debug_assert!(attempts.len() <= 2);

    let mut notes: Vec<String> = Vec::new();
    if input.fallback.is_some() {
        let mut usable: Vec<Attempt> = attempts
            .iter()
            .filter(|attempt| attempt.bin_path.is_some())
            .cloned()
            .collect();
        let main = &attempts[0];
        let fallback = &attempts[1];
        if main.bin_path.is_some() {
            let left = (input.cooldown_left)(main.provider, &main.model);
            if left > 0.0 && usable.len() > 1 {
                let model = if main.model.is_empty() {
                    "its model"
                } else {
                    main.model.as_str()
                };
                notes.push(format!(
                    "{} quota for {} resets in {} — using {} CLI",
                    main.provider,
                    model,
                    format_duration(left),
                    fallback.provider
                ));
                usable.remove(0);
            }
        } else {
            notes.push(format!(
                "`{}` CLI not found — using {} CLI",
                main.cli_bin, fallback.provider
            ));
        }
        return Plan {
            attempts: usable,
            notes,
        };
    }
    attempts.retain(|attempt| attempt.bin_path.is_some());
    Plan { attempts, notes }
}

/// Build one attempt with its model and resolved binary.
fn build_attempt(input: &PlanInput<'_>, provider: CliProvider) -> Attempt {
    let cli_bin = provider.defaults().bin.to_string();
    let models = (input.models)(provider);
    let selection = select_model(
        input.mode,
        input.sources_mode,
        input.pasted_item_count,
        &models,
    );
    // An empty path means the lookup found nothing usable, same as a miss.
    let bin_path = (input.bin_lookup)(&cli_bin).filter(|path| !path.is_empty());
    let attempt = Attempt {
        provider,
        cli_bin,
        bin_path,
        model: selection.model,
        route_reason: selection.route_reason,
    };
    debug_assert_eq!(attempt.provider, provider);
    attempt
}

/// The route reason shown for an attempt, marked when it is the fallback.
pub fn route_reason_for(attempt: &Attempt, primary: CliProvider) -> String {
    if attempt.provider != primary {
        format!("{} · fallback", attempt.route_reason)
    } else {
        attempt.route_reason.clone()
    }
}

/// What the turn loop does after one attempt failed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TurnFailureAction {
    /// Surface the error and stop.
    ShowError { message: String },
    /// Announce the switch and run the next attempt.
    Fallback {
        next_provider: CliProvider,
        status: StreamEvent,
        quota: bool,
    },
}

/// Decide between the fallback and a visible error.
///
/// A turn that already streamed text never falls back: the user has seen part
/// of an answer that a second CLI cannot continue.
pub fn failure_action(
    attempts: &[Attempt],
    index: usize,
    error_message: &str,
    streamed: bool,
) -> TurnFailureAction {
    assert!(!attempts.is_empty(), "at least one attempt is required");
    assert!(index < attempts.len(), "attempt index out of range");
    let quota = is_quota_error(Some(error_message));
    if streamed || index + 1 == attempts.len() {
        return TurnFailureAction::ShowError {
            message: error_message.to_string(),
        };
    }
    let current = attempts[index].provider;
    let next = attempts[index + 1].provider;
    let reason = if quota { "quota reached" } else { "failed" };
    let label = format!(
        "{} {} — answering with {} CLI instead...",
        current, reason, next
    );
    TurnFailureAction::Fallback {
        next_provider: next,
        status: StreamEvent::status(next.as_str(), label),
        quota,
    }
}
