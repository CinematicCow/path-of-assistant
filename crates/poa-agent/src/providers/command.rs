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
/// An empty model omits the model flag, so the CLI uses its own default.
pub fn build_turn_command(input: &TurnCommandInput<'_>) -> CommandSpec {
    assert!(
        !input.bin_path.is_empty(),
        "CLI binary path must not be empty"
    );
    let mut args: Vec<String> = Vec::new();
    let mut env: Vec<(String, String)> = Vec::new();
    let conversation = input.conversation_id.filter(|id| !id.is_empty());
    match input.provider {
        CliProvider::Agy => {
            push_model(&mut args, "--model", input.model);
            push_all(
                &mut args,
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
            push_value(&mut args, "--conversation", conversation);
        }
        CliProvider::Gemini | CliProvider::Qwen => {
            push_all(&mut args, &["--output-format", "stream-json", "--yolo"]);
            push_model(&mut args, "-m", input.model);
            push_value(&mut args, "--resume", conversation);
        }
        CliProvider::Codex => {
            push_all(
                &mut args,
                &["--search", "exec", "--json", "--skip-git-repo-check"],
            );
            push_model(&mut args, "-m", input.model);
            for image in input.image_paths {
                push_all(&mut args, &["-i", image]);
            }
            args.push("-".to_string());
        }
        CliProvider::Claude => {
            push_all(
                &mut args,
                &[
                    "-p",
                    "--output-format",
                    "stream-json",
                    "--verbose",
                    "--include-partial-messages",
                    "--dangerously-skip-permissions",
                ],
            );
            push_model(&mut args, "--model", input.model);
            push_value(&mut args, "--resume", conversation);
        }
        CliProvider::OpenCode => {
            push_all(&mut args, &["run", "--format", "json"]);
            push_model(&mut args, "--model", input.model);
            push_value(&mut args, "--session", conversation);
            for image in input.image_paths {
                push_all(&mut args, &["-f", image]);
            }
            if !input.opencode_permission_set {
                env.push((
                    "OPENCODE_PERMISSION".to_string(),
                    OPENCODE_PERMISSION_DEFAULT.to_string(),
                ));
            }
        }
        CliProvider::Cursor => {
            push_all(
                &mut args,
                &[
                    "-p",
                    "--output-format",
                    "stream-json",
                    "--stream-partial-output",
                    "--force",
                ],
            );
            push_model(&mut args, "--model", input.model);
            push_value(&mut args, "--resume", conversation);
        }
        CliProvider::Copilot => {
            push_all(&mut args, &["-p", "--allow-all-tools", "--silent"]);
            push_model(&mut args, "--model", input.model);
        }
        CliProvider::Amp => {
            push_all(
                &mut args,
                &["-x", "--stream-json", "--dangerously-allow-all"],
            );
            push_model(&mut args, "--model", input.model);
        }
        CliProvider::Goose => {
            push_all(
                &mut args,
                &["run", "--output-format", "stream-json", "-q", "-i", "-"],
            );
            if !input.model.is_empty() {
                env.push(("GOOSE_MODEL".to_string(), input.model.to_string()));
            }
        }
    }
    let spec = CommandSpec {
        program: input.bin_path.to_string(),
        args,
        env,
    };
    debug_assert_eq!(spec.program, input.bin_path);
    debug_assert!(!spec.args.is_empty(), "every provider needs arguments");
    spec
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

/// Append a flag and its value when the value is not empty.
fn push_model(args: &mut Vec<String>, flag: &str, model: &str) {
    if !model.is_empty() {
        args.push(flag.to_string());
        args.push(model.to_string());
    }
}

/// Append a flag and its value when a value exists.
fn push_value(args: &mut Vec<String>, flag: &str, value: Option<&str>) {
    if let Some(value) = value {
        assert!(!value.is_empty(), "conversation ID must not be empty");
        args.push(flag.to_string());
        args.push(value.to_string());
    }
}

/// Append every entry of a fixed flag list.
fn push_all(args: &mut Vec<String>, values: &[&str]) {
    for value in values {
        args.push((*value).to_string());
    }
}
