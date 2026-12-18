//! Local AI CLI providers: models, commands, stream parsing, quota, and fallback.
//!
//! This ports the provider layer of the original `backend/app/agent.py`. The
//! pieces are pure: process spawning and I/O stay in `chat`.

mod command;
mod conversation;
mod events;
mod line_buffer;
mod parsers;
mod plan;
mod provider;
mod quota;

pub use command::{
    CommandSpec, OPENCODE_PERMISSION_DEFAULT, TurnCommandInput, build_turn_command, stdin_payload,
};
pub use conversation::{
    decode_provider_conv_id, encode_provider_conv_id, resumable_conversation_id,
};
pub use events::{StreamEvent, Usage, UsageKeys, describe_tool, truncate_chars};
pub use line_buffer::{LineBuffer, MAX_LINE_BYTES};
pub use parsers::{
    AgyParser, AmpParser, ClaudeParser, CodexParser, CopilotParser, CursorParser, GeminiParser,
    GooseParser, OpenCodeParser, TurnParser,
};
pub use plan::{
    Attempt, BinLookup, CooldownLeft, ModelsFor, Plan, PlanInput, TurnFailureAction,
    failure_action, plan_cli_attempts, route_reason_for,
};
pub use provider::{
    ALL_PROVIDERS, CliProvider, DEFAULT_CLI_TIMEOUT_SECONDS, ModelMode, ModelSelection,
    ProviderDefaults, ProviderModels, display_model, fallback_cli_provider, select_model,
};
pub use quota::{
    DEFAULT_QUOTA_COOLDOWN_SECONDS, MAX_QUOTA_COOLDOWN_SECONDS, QuotaCooldowns, format_duration,
    is_quota_error, quota_cooldown_seconds,
};
