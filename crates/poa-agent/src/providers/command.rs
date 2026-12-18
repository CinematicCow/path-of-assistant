//! Exact CLI command lines, environment, and stdin payloads per provider.

use serde_json::Value;

use super::provider::CliProvider;

/// The permission map OpenCode gets when the environment does not set one.
pub const OPENCODE_PERMISSION_DEFAULT: &str = r#"{"*": "allow", "edit": "deny", "write": "deny"}"#;

/// One CLI invocation, without process handles.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    /// Environment entries to set on top of the inherited environment.
    pub env: Vec<(String, String)>,
}

/// Inputs for one turn's command.
#[derive(Clone, Copy, Debug)]
pub struct TurnCommandInput<'a> {
    pub provider: CliProvider,
    pub bin_path: &'a str,
    pub model: &'a str,
    pub conversation_id: Option<&'a str>,
    pub image_paths: &'a [String],
    /// True when `OPENCODE_PERMISSION` is already in the environment.
    pub opencode_permission_set: bool,
}

/// Build the exact command for one provider.
///
/// An empty `bin_path` names no CLI, so the command is unavailable and this
/// returns `None`. An empty model omits the model flag, so the CLI uses its
/// own default.
pub fn build_turn_command(input: &TurnCommandInput<'_>) -> Option<CommandSpec> {
    if input.bin_path.is_empty() {
        return None;
    }
    let mut args: Vec<String> = Vec::new();
    let mut env: Vec<(String, String)> = Vec::new();
    push_provider_args(input, &mut args, &mut env);
    let spec = CommandSpec {
        program: input.bin_path.to_string(),
        args,
        env,
    };
    debug_assert_eq!(spec.program, input.bin_path);
    debug_assert!(!spec.args.is_empty(), "every provider needs arguments");
    Some(spec)
}

/// Append the arguments and environment for one provider.
fn push_provider_args(
    input: &TurnCommandInput<'_>,
    args: &mut Vec<String>,
    env: &mut Vec<(String, String)>,
) {
    let conversation = input.conversation_id.filter(|id| !id.is_empty());
    match input.provider {
        CliProvider::Agy => push_agy_args(args, input.model, conversation),
        CliProvider::Gemini | CliProvider::Qwen => {
            push_gemini_qwen_args(args, input.model, conversation);
        }
        CliProvider::Codex => push_codex_args(args, input.model, input.image_paths),
        CliProvider::Claude => push_claude_args(args, input.model, conversation),
        CliProvider::OpenCode => push_opencode_args(
            args,
            env,
            input.model,
            conversation,
            input.image_paths,
            input.opencode_permission_set,
        ),
        CliProvider::Cursor => push_cursor_args(args, input.model, conversation),
        CliProvider::Copilot => push_copilot_args(args, input.model),
        CliProvider::Amp => push_amp_args(args, input.model),
        CliProvider::Goose => push_goose_args(args, env, input.model),
    }
}

fn push_agy_args(args: &mut Vec<String>, model: &str, conversation: Option<&str>) {
    push_arg(args, "--model", model);
    push_all(
        args,
        &[
            "--mode",
            "auto",
            "--dangerously-skip-permissions",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--disable-slash-commands",
        ],
    );
    push_value(args, "--conversation", conversation);
    debug_assert!(args.iter().any(|arg| arg == "--mode"));
}

fn push_gemini_qwen_args(args: &mut Vec<String>, model: &str, conversation: Option<&str>) {
    push_all(args, &["--output-format", "stream-json", "--yolo"]);
    push_arg(args, "-m", model);
    push_value(args, "--resume", conversation);
    debug_assert!(args.iter().any(|arg| arg == "--yolo"));
}

fn push_codex_args(args: &mut Vec<String>, model: &str, images: &[String]) {
    push_all(
        args,
        &["--search", "exec", "--json", "--skip-git-repo-check"],
    );
    push_arg(args, "-m", model);
    for image in images {
        push_arg(args, "-i", image);
    }
    args.push("-".to_string());
    debug_assert_eq!(args.last().map(String::as_str), Some("-"));
}

fn push_claude_args(args: &mut Vec<String>, model: &str, conversation: Option<&str>) {
    push_all(
        args,
        &[
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--dangerously-skip-permissions",
        ],
    );
    push_arg(args, "--model", model);
    push_value(args, "--resume", conversation);
    debug_assert!(args.iter().any(|arg| arg == "-p"));
}

fn push_opencode_args(
    args: &mut Vec<String>,
    env: &mut Vec<(String, String)>,
    model: &str,
    conversation: Option<&str>,
    images: &[String],
    permission_set: bool,
) {
    push_all(args, &["run", "--format", "json"]);
    push_arg(args, "--model", model);
    push_value(args, "--session", conversation);
    for image in images {
        push_arg(args, "-f", image);
    }
    if !permission_set {
        env.push((
            "OPENCODE_PERMISSION".to_string(),
            OPENCODE_PERMISSION_DEFAULT.to_string(),
        ));
    }
    debug_assert!(args.iter().any(|arg| arg == "run"));
    debug_assert!(env.len() <= 1);
}

fn push_cursor_args(args: &mut Vec<String>, model: &str, conversation: Option<&str>) {
    push_all(
        args,
        &[
            "-p",
            "--output-format",
            "stream-json",
            "--stream-partial-output",
            "--force",
        ],
    );
    push_arg(args, "--model", model);
    push_value(args, "--resume", conversation);
    debug_assert!(args.iter().any(|arg| arg == "--force"));
}

fn push_copilot_args(args: &mut Vec<String>, model: &str) {
    push_all(args, &["-p", "--allow-all-tools", "--silent"]);
    push_arg(args, "--model", model);
    debug_assert!(args.iter().any(|arg| arg == "--silent"));
}

fn push_amp_args(args: &mut Vec<String>, model: &str) {
    push_all(args, &["-x", "--stream-json", "--dangerously-allow-all"]);
    push_arg(args, "--model", model);
    debug_assert!(args.iter().any(|arg| arg == "-x"));
}

fn push_goose_args(args: &mut Vec<String>, env: &mut Vec<(String, String)>, model: &str) {
    push_all(
        args,
        &["run", "--output-format", "stream-json", "-q", "-i", "-"],
    );
    if !model.is_empty() {
        env.push(("GOOSE_MODEL".to_string(), model.to_string()));
    }
    debug_assert!(args.iter().any(|arg| arg == "run"));
    debug_assert!(env.len() <= 1);
}

/// What to write on the CLI's stdin.
///
/// `agy` reads one NDJSON user message; every other provider reads the prompt.
pub fn stdin_payload(provider: CliProvider, prompt: &str) -> String {
    match provider {
        CliProvider::Agy => {
            let content = Value::String(prompt.to_string()).to_string();
            format!("{{\"event\": \"user\", \"message\": {{\"content\": {content}}}}}\n")
        }
        _ => prompt.to_string(),
    }
}

/// Append a flag and its value when the value is usable.
///
/// A value that starts with `-` is dropped, together with its flag: the CLI
/// would read it as another flag. The CLI then uses its own default.
fn push_arg(args: &mut Vec<String>, flag: &str, value: &str) {
    debug_assert!(flag.starts_with('-'), "flag must start with '-'");
    if value.is_empty() {
        return;
    }
    if value.starts_with('-') {
        return;
    }
    let before = args.len();
    args.push(flag.to_string());
    args.push(value.to_string());
    debug_assert_eq!(args.len(), before + 2);
}

/// Append a flag and its optional value when the value is usable.
fn push_value(args: &mut Vec<String>, flag: &str, value: Option<&str>) {
    if let Some(value) = value {
        push_arg(args, flag, value);
    }
}

/// Append every entry of a fixed flag list.
fn push_all(args: &mut Vec<String>, values: &[&str]) {
    for value in values {
        args.push((*value).to_string());
    }
}
