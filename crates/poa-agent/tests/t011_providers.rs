//! Port of `backend/tests/test_cli_providers.py` plus command and parser edges.

use poa_agent::providers::{
    ALL_PROVIDERS, AgyParser, CliProvider, CommandSpec, LineBuffer, MAX_LINE_BYTES, ModelMode,
    ModelSelection, OPENCODE_PERMISSION_DEFAULT, StreamEvent, TurnCommandInput, TurnParser, Usage,
    build_turn_command, decode_provider_conv_id, describe_tool, encode_provider_conv_id,
    resumable_conversation_id, select_model, stdin_payload,
};
use serde_json::{Value, json};

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

fn command(
    provider: CliProvider,
    model: &str,
    conversation: Option<&str>,
    images: &[String],
) -> CommandSpec {
    build_turn_command(&TurnCommandInput {
        provider,
        bin_path: provider.defaults().bin,
        model,
        conversation_id: conversation,
        image_paths: images,
        opencode_permission_set: false,
    })
    .expect("default binary path is not empty")
}

fn tokens(events: &[StreamEvent]) -> String {
    events
        .iter()
        .filter_map(|event| match event {
            StreamEvent::Token { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn statuses(events: &[StreamEvent]) -> Vec<(String, String)> {
    events
        .iter()
        .filter_map(|event| match event {
            StreamEvent::Status { tool, label } => Some((tool.clone(), label.clone())),
            _ => None,
        })
        .collect()
}

fn turn_result(events: &[StreamEvent]) -> (String, String, Usage, bool) {
    for event in events {
        if let StreamEvent::TurnResult {
            conversation_id,
            response,
            usage,
            streamed_any_delta,
        } = event
        {
            return (
                conversation_id.clone(),
                response.clone(),
                *usage,
                *streamed_any_delta,
            );
        }
    }
    panic!("no turn result in {events:?}");
}

fn turn_error(events: &[StreamEvent]) -> (String, bool) {
    for event in events {
        if let StreamEvent::Error {
            message,
            streamed_any_delta,
        } = event
        {
            return (message.clone(), *streamed_any_delta);
        }
    }
    panic!("no error event in {events:?}");
}

fn has_result(events: &[StreamEvent]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, StreamEvent::TurnResult { .. }))
}

fn has_error(events: &[StreamEvent]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, StreamEvent::Error { .. }))
}

fn run_lines(
    provider: CliProvider,
    lines: &[String],
    exit_code: i32,
    stderr: &str,
) -> Vec<StreamEvent> {
    let mut parser = TurnParser::for_provider(provider, None);
    let mut out = Vec::new();
    for line in lines {
        parser.push_line(line, &mut out);
    }
    parser.finish(exit_code, stderr, &mut out);
    out
}

fn run_json(
    provider: CliProvider,
    lines: &[Value],
    exit_code: i32,
    stderr: &str,
) -> Vec<StreamEvent> {
    let lines: Vec<String> = lines.iter().map(Value::to_string).collect();
    run_lines(provider, &lines, exit_code, stderr)
}

fn json_lines(lines: &[Value]) -> Vec<String> {
    lines.iter().map(Value::to_string).collect()
}

#[test]
fn provider_strings_and_defaults_match_the_original_settings() {
    let expected = [
        (
            "agy",
            "agy",
            "gemini-4-neon-low",
            "gemini-4-neon-medium",
            "gemini-4-neon-high",
        ),
        (
            "gemini",
            "gemini",
            "gemini-2.5-flash",
            "gemini-2.5-pro",
            "gemini-2.5-pro",
        ),
        ("codex", "codex", "", "", ""),
        ("claude", "claude", "haiku", "sonnet", "opus"),
        ("opencode", "opencode", "", "", ""),
        ("cursor", "agent", "", "", ""),
        ("copilot", "copilot", "", "", ""),
        ("qwen", "qwen", "", "", ""),
        ("amp", "amp", "", "", ""),
        ("goose", "goose", "", "", ""),
    ];
    assert_eq!(ALL_PROVIDERS.len(), expected.len());
    for (name, bin, fast, auto, deep) in expected {
        let provider = CliProvider::parse(name).expect("known provider");
        let defaults = provider.defaults();
        assert_eq!(defaults.bin, bin, "{name}");
        assert_eq!(defaults.fast_model, fast, "{name}");
        assert_eq!(defaults.auto_model, auto, "{name}");
        assert_eq!(defaults.deep_model, deep, "{name}");
        assert_eq!(defaults.timeout_seconds, 120, "{name}");
        assert_eq!(provider.to_string(), name);
        assert_eq!(provider.as_str(), name);
    }
    assert_eq!(CliProvider::parse("nope"), None);
    assert_eq!(CliProvider::parse("AGY"), None);
    assert_eq!(CliProvider::parse(""), None);
}

#[test]
fn select_model_follows_the_tier_and_the_sources() {
    let models = CliProvider::Agy.models();
    assert_eq!(
        select_model(ModelMode::Fast, "wiki_only", 0, &models),
        ModelSelection {
            model: "gemini-4-neon-low".to_string(),
            route_reason: "Fast".to_string(),
        }
    );
    assert_eq!(
        select_model(ModelMode::Deep, "wiki_only", 0, &models).route_reason,
        "Deep"
    );
    assert_eq!(
        select_model(ModelMode::Auto, "wiki_only", 0, &models).route_reason,
        "Auto (Balanced)"
    );
    assert_eq!(
        select_model(ModelMode::Auto, "full", 0, &models).route_reason,
        "Auto (Deep)"
    );
    assert_eq!(
        select_model(ModelMode::Auto, "wiki_only", 2, &models).route_reason,
        "Auto (Deep)"
    );
    assert_eq!(
        select_model(ModelMode::Auto, "wiki_only", 1, &models).route_reason,
        "Auto (Balanced)"
    );
    let codex = CliProvider::Codex.models();
    assert_eq!(
        select_model(ModelMode::Deep, "wiki_only", 0, &codex).model,
        ""
    );
    assert_eq!(ModelMode::parse("fast"), ModelMode::Fast);
    assert_eq!(ModelMode::parse("deep"), ModelMode::Deep);
    assert_eq!(ModelMode::parse("weird"), ModelMode::Auto);
    assert_eq!(ModelMode::default(), ModelMode::Auto);
    assert_eq!(ModelMode::Fast.as_str(), "fast");
}

#[test]
fn provider_scoped_conversation_id() {
    assert_eq!(
        encode_provider_conv_id(CliProvider::Gemini, "sess-123"),
        "gemini:sess-123"
    );
    assert_eq!(
        decode_provider_conv_id(CliProvider::Gemini, "gemini:sess-123"),
        "sess-123"
    );
    assert_eq!(
        decode_provider_conv_id(CliProvider::Agy, "gemini:sess-123"),
        ""
    );
    assert_eq!(
        decode_provider_conv_id(CliProvider::Agy, "legacy-uuid-1234"),
        "legacy-uuid-1234"
    );
    assert_eq!(
        decode_provider_conv_id(CliProvider::Gemini, "legacy-uuid-1234"),
        ""
    );
    assert_eq!(
        decode_provider_conv_id(CliProvider::Claude, "claude:abc"),
        "abc"
    );
    assert_eq!(
        encode_provider_conv_id(CliProvider::OpenCode, "ses_123"),
        "opencode:ses_123"
    );
    assert_eq!(
        decode_provider_conv_id(CliProvider::OpenCode, "opencode:ses_123"),
        "ses_123"
    );
    assert_eq!(
        decode_provider_conv_id(CliProvider::Agy, "opencode:ses_123"),
        ""
    );
    assert_eq!(encode_provider_conv_id(CliProvider::Agy, "   "), "");
    assert_eq!(
        decode_provider_conv_id(CliProvider::Agy, " agy: raw "),
        "raw"
    );
    assert_eq!(decode_provider_conv_id(CliProvider::Claude, "claude:"), "");
    assert_eq!(decode_provider_conv_id(CliProvider::Claude, "  "), "");
}

#[test]
fn resumable_providers_match_the_original() {
    let resumable = [
        CliProvider::Agy,
        CliProvider::Gemini,
        CliProvider::Claude,
        CliProvider::OpenCode,
        CliProvider::Cursor,
        CliProvider::Qwen,
    ];
    for provider in ALL_PROVIDERS {
        assert_eq!(provider.is_resumable(), resumable.contains(&provider));
        let stored = encode_provider_conv_id(provider, "id-1");
        let expected = if provider.is_resumable() {
            Some("id-1".to_string())
        } else {
            None
        };
        assert_eq!(resumable_conversation_id(provider, &stored), expected);
    }
    assert_eq!(
        resumable_conversation_id(CliProvider::Agy, "legacy"),
        Some("legacy".to_string())
    );
    assert_eq!(
        resumable_conversation_id(CliProvider::Codex, "legacy"),
        None
    );
}

#[test]
fn agy_command_is_exact() {
    let spec = command(CliProvider::Agy, "gemini-4-neon-high", Some("conv-1"), &[]);
    assert_eq!(spec.program, "agy");
    assert_eq!(
        spec.args,
        strings(&[
            "--model",
            "gemini-4-neon-high",
            "--mode",
            "auto",
            "--dangerously-skip-permissions",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--disable-slash-commands",
            "--conversation",
            "conv-1",
        ])
    );
    let spec = command(CliProvider::Agy, "", None, &[]);
    assert!(!spec.args.contains(&"--model".to_string()));
    assert!(!spec.args.contains(&"--conversation".to_string()));
}

#[test]
fn gemini_and_qwen_commands_are_exact() {
    let spec = command(CliProvider::Gemini, "gemini-2.5-pro", Some("s1"), &[]);
    assert_eq!(spec.program, "gemini");
    assert_eq!(
        spec.args,
        strings(&[
            "--output-format",
            "stream-json",
            "--yolo",
            "-m",
            "gemini-2.5-pro",
            "--resume",
            "s1",
        ])
    );
    let spec = command(CliProvider::Qwen, "", None, &[]);
    assert_eq!(spec.program, "qwen");
    assert_eq!(
        spec.args,
        strings(&["--output-format", "stream-json", "--yolo"])
    );
}

#[test]
fn codex_command_matches_the_original_spawn_arguments() {
    let spec = command(CliProvider::Codex, "", None, &[]);
    assert_eq!(
        spec.args,
        strings(&["--search", "exec", "--json", "--skip-git-repo-check", "-"])
    );
    let images = vec!["shot.png".to_string()];
    let spec = command(CliProvider::Codex, "o3", None, &images);
    assert_eq!(
        spec.args,
        strings(&[
            "--search",
            "exec",
            "--json",
            "--skip-git-repo-check",
            "-m",
            "o3",
            "-i",
            "shot.png",
            "-",
        ])
    );
}

#[test]
fn claude_cursor_copilot_amp_commands_are_exact() {
    let spec = command(CliProvider::Claude, "sonnet", Some("c1"), &[]);
    assert_eq!(
        spec.args,
        strings(&[
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--dangerously-skip-permissions",
            "--model",
            "sonnet",
            "--resume",
            "c1",
        ])
    );
    let spec = command(CliProvider::Cursor, "", None, &[]);
    assert_eq!(spec.program, "agent");
    assert_eq!(
        spec.args,
        strings(&[
            "-p",
            "--output-format",
            "stream-json",
            "--stream-partial-output",
            "--force",
        ])
    );
    let spec = command(CliProvider::Copilot, "gpt", None, &[]);
    assert_eq!(
        spec.args,
        strings(&["-p", "--allow-all-tools", "--silent", "--model", "gpt"])
    );
    let spec = command(CliProvider::Amp, "", None, &[]);
    assert_eq!(
        spec.args,
        strings(&["-x", "--stream-json", "--dangerously-allow-all"])
    );
}

#[test]
fn opencode_command_and_permission_env_are_exact() {
    let images = vec!["a.png".to_string(), "b.png".to_string()];
    let spec = command(
        CliProvider::OpenCode,
        "google/gemini-2.5-pro",
        Some("ses_prev"),
        &images,
    );
    assert_eq!(
        spec.args,
        strings(&[
            "run",
            "--format",
            "json",
            "--model",
            "google/gemini-2.5-pro",
            "--session",
            "ses_prev",
            "-f",
            "a.png",
            "-f",
            "b.png",
        ])
    );
    assert_eq!(
        spec.env,
        vec![(
            "OPENCODE_PERMISSION".to_string(),
            OPENCODE_PERMISSION_DEFAULT.to_string()
        )]
    );
    let spec = build_turn_command(&TurnCommandInput {
        provider: CliProvider::OpenCode,
        bin_path: "opencode",
        model: "",
        conversation_id: None,
        image_paths: &[],
        opencode_permission_set: true,
    })
    .expect("bin path is set");
    assert!(spec.env.is_empty());
}

#[test]
fn goose_model_goes_to_the_environment_not_the_arguments() {
    let spec = command(CliProvider::Goose, "deepseek", None, &[]);
    assert_eq!(
        spec.args,
        strings(&["run", "--output-format", "stream-json", "-q", "-i", "-"])
    );
    assert_eq!(
        spec.env,
        vec![("GOOSE_MODEL".to_string(), "deepseek".to_string())]
    );
    let spec = command(CliProvider::Goose, "", None, &[]);
    assert!(spec.env.is_empty());
}

#[test]
fn images_are_only_passed_to_codex_and_opencode() {
    let images = vec!["shot.png".to_string()];
    for provider in ALL_PROVIDERS {
        let spec = command(provider, "", None, &images);
        let passed = spec.args.iter().any(|arg| arg == "shot.png");
        let expected = matches!(provider, CliProvider::Codex | CliProvider::OpenCode);
        assert_eq!(passed, expected, "{provider}");
    }
}

#[test]
fn empty_bin_path_builds_no_command() {
    let input = TurnCommandInput {
        provider: CliProvider::Agy,
        bin_path: "",
        model: "gemini-4-neon-high",
        conversation_id: Some("conv-1"),
        image_paths: &[],
        opencode_permission_set: false,
    };
    assert_eq!(build_turn_command(&input), None);
}

#[test]
fn dash_leading_values_are_dropped_with_their_flag() {
    let spec = command(CliProvider::Agy, "-model", Some("-conv"), &[]);
    assert!(!spec.args.iter().any(|arg| arg == "--model"));
    assert!(!spec.args.iter().any(|arg| arg == "-model"));
    assert!(!spec.args.iter().any(|arg| arg == "--conversation"));
    assert!(!spec.args.iter().any(|arg| arg == "-conv"));

    let spec = command(CliProvider::Claude, "", Some("-"), &[]);
    assert!(!spec.args.iter().any(|arg| arg == "--resume"));
    assert!(!spec.args.iter().any(|arg| arg == "-"));

    let images = strings(&["-shot.png", "ok.png"]);
    for provider in [CliProvider::Codex, CliProvider::OpenCode] {
        let spec = command(provider, "", None, &images);
        let flag = if provider == CliProvider::Codex {
            "-i"
        } else {
            "-f"
        };
        assert_eq!(spec.args.iter().filter(|arg| *arg == flag).count(), 1);
        assert!(spec.args.iter().any(|arg| arg == "ok.png"), "{provider}");
        assert!(
            !spec.args.iter().any(|arg| arg == "-shot.png"),
            "{provider}"
        );
    }
}

#[test]
fn stdin_payload_is_ndjson_only_for_agy() {
    assert_eq!(
        stdin_payload(CliProvider::Agy, "hi \"there\"\n"),
        "{\"event\": \"user\", \"message\": {\"content\": \"hi \\\"there\\\"\\n\"}}\n"
    );
    assert_eq!(stdin_payload(CliProvider::Gemini, "hi"), "hi");
    assert_eq!(stdin_payload(CliProvider::Codex, ""), "");
}

#[test]
fn agy_parses_init_steps_and_result() {
    let mut parser = AgyParser::new(Some("old"));
    let mut out = Vec::new();
    parser.push_line(
        &json!({"event": "init", "conversation_id": "new"}).to_string(),
        &mut out,
    );
    parser.push_line(
        &json!({
            "event": "step_update",
            "step_update": {"step_type": "agent_response", "text_delta": "Hi "}
        })
        .to_string(),
        &mut out,
    );
    parser.push_line(
        &json!({
            "event": "step_update",
            "step_update": {
                "step_type": "tool",
                "state": "ACTIVE",
                "tool_name": "run_command",
                "tool_info": {"parameters": {"CommandLine": "poa-tool tree-path"}}
            }
        })
        .to_string(),
        &mut out,
    );
    parser.push_line(
        &json!({"event": "result", "result": {"conversation_id": "new", "status": "SUCCESS",
            "response": "Hi there", "usage": {"input_tokens": 5, "output_tokens": 2,
            "cache_read_tokens": 1}}})
        .to_string(),
        &mut out,
    );
    assert_eq!(tokens(&out), "Hi ");
    assert_eq!(
        statuses(&out),
        vec![(
            "run_command".to_string(),
            "Calculating passive tree path & point cost...".to_string()
        )]
    );
    let (conversation, response, usage, streamed) = turn_result(&out);
    assert_eq!(conversation, "new");
    assert_eq!(response, "Hi there");
    assert_eq!(usage, Usage::new(5, 2, 1));
    assert!(streamed);
}

#[test]
fn agy_result_error_stops_the_turn() {
    let mut parser = AgyParser::new(None);
    let mut out = Vec::new();
    parser.push_line(
        &json!({"event": "result", "result": {"status": "ERROR", "error": "quota reached"}})
            .to_string(),
        &mut out,
    );
    parser.push_line(
        &json!({
            "event": "step_update",
            "step_update": {"step_type": "agent_response", "text_delta": "late"}
        })
        .to_string(),
        &mut out,
    );
    assert_eq!(turn_error(&out), ("quota reached".to_string(), false));
    assert_eq!(tokens(&out), "");
    assert!(!has_result(&out));
}

#[test]
fn gemini_turn_streaming() {
    let events = run_json(
        CliProvider::Gemini,
        &[
            json!({"type": "init", "session_id": "gem-1"}),
            json!({"type": "tool_use", "tool_name": "run_command",
                "parameters": {"CommandLine": "python scripts/poe2_tool.py tree-search"}}),
            json!({"type": "message", "role": "assistant", "content": "Hello "}),
            json!({"type": "message", "role": "assistant", "content": "Exile!"}),
            json!({"type": "result", "status": "success", "session_id": "gem-1",
                "stats": {"input_tokens": 100, "output_tokens": 25}}),
        ],
        0,
        "",
    );
    assert_eq!(tokens(&events), "Hello Exile!");
    assert_eq!(statuses(&events).len(), 1);
    let (conversation, _, usage, _) = turn_result(&events);
    assert_eq!(conversation, "gem-1");
    assert_eq!(usage.input_tokens, 100);
}

#[test]
fn codex_turn_streaming() {
    let events = run_json(
        CliProvider::Codex,
        &[
            json!({"type": "thread.started", "thread_id": "th-9"}),
            json!({"type": "item.started",
                "item": {"type": "web_search", "query": "poe2 patch 1.0"}}),
            json!({"type": "item.completed",
                "item": {"type": "agent_message", "text": "Lightning Arrow scales well."}}),
            json!({"type": "turn.completed",
                "usage": {"input_tokens": 210, "output_tokens": 40, "cached_input_tokens": 50}}),
        ],
        0,
        "",
    );
    assert_eq!(tokens(&events), "Lightning Arrow scales well.");
    let (_, _, usage, _) = turn_result(&events);
    assert_eq!(usage.input_tokens, 210);
    assert_eq!(usage.cache_read_tokens, 50);
}

#[test]
fn codex_final_message_after_progress() {
    for end_event in ["turn.completed", "turn.failed", "none"] {
        let mut lines = vec![
            json!({"type": "item.completed",
                "item": {"type": "agent_message", "text": "Checking gear."}}),
            json!({"type": "item.completed",
                "item": {"type": "agent_message", "text": "Checking passives."}}),
            json!({"type": "item.completed",
                "item": {"type": "agent_message", "text": "Upgrade fire resistance."}}),
        ];
        if end_event != "none" {
            lines.push(json!({"type": end_event}));
        }
        let events = run_json(CliProvider::Codex, &lines, 0, "");
        if end_event == "turn.failed" {
            assert_eq!(tokens(&events), "");
            assert!(matches!(events.last(), Some(StreamEvent::Error { .. })));
        } else {
            assert_eq!(tokens(&events), "Upgrade fire resistance.");
            let (_, response, _, _) = turn_result(&events);
            assert_eq!(response, "Upgrade fire resistance.");
        }
    }
}

#[test]
fn codex_error_message_prefers_the_error_object() {
    let events = run_json(
        CliProvider::Codex,
        &[json!({"type": "turn.failed", "error": {"message": "model overloaded"}})],
        0,
        "",
    );
    assert_eq!(turn_error(&events).0, "model overloaded");
}

#[test]
fn claude_turn_streaming() {
    let events = run_json(
        CliProvider::Claude,
        &[
            json!({"type": "system", "subtype": "init", "session_id": "cl-42"}),
            json!({"type": "stream_event", "event": {"type": "content_block_delta",
                "delta": {"type": "text_delta", "text": "Use Tailwind "}}}),
            json!({"type": "stream_event", "event": {"type": "content_block_delta",
                "delta": {"type": "text_delta", "text": "for speed."}}}),
            json!({"type": "result", "subtype": "success", "is_error": false,
                "session_id": "cl-42", "result": "Use Tailwind for speed.",
                "usage": {"input_tokens": 300, "output_tokens": 15}}),
        ],
        0,
        "",
    );
    assert_eq!(tokens(&events), "Use Tailwind for speed.");
    let (conversation, _, usage, _) = turn_result(&events);
    assert_eq!(conversation, "cl-42");
    assert_eq!(usage.output_tokens, 15);
}

#[test]
fn claude_tool_use_is_normalized_for_the_label() {
    let events = run_json(
        CliProvider::Claude,
        &[json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "Bash", "input": {"command": "poa-tool tree-search"}}
        ]}})],
        0,
        "",
    );
    assert_eq!(
        statuses(&events),
        vec![(
            "Bash".to_string(),
            "Searching PoE 2 Passive Tree (v1.0)...".to_string()
        )]
    );
}

#[test]
fn claude_error_result_is_reported() {
    let events = run_json(
        CliProvider::Claude,
        &[json!({"type": "result", "is_error": true, "result": "bad key"})],
        0,
        "",
    );
    assert_eq!(turn_error(&events), ("bad key".to_string(), false));
}

#[test]
fn claude_text_around_a_tool_call_is_not_glued_together() {
    let stream = |event: Value| json!({"type": "stream_event", "event": event});
    let text = |value: &str| {
        vec![
            stream(json!({"type": "content_block_start", "content_block": {"type": "text"}})),
            stream(json!({"type": "content_block_delta",
                "delta": {"type": "text_delta", "text": value}})),
        ]
    };
    let mut lines = text("First.");
    lines.push(stream(
        json!({"type": "content_block_start", "content_block": {"type": "tool_use"}}),
    ));
    lines.extend(text("Second."));
    lines.push(
        json!({"type": "result", "subtype": "success", "session_id": "c",
        "result": "Second."}),
    );
    let events = run_json(CliProvider::Claude, &lines, 0, "");
    assert_eq!(tokens(&events), "First.\n\nSecond.");
}

#[test]
fn timeout_messages_match_each_provider() {
    for provider in ALL_PROVIDERS {
        let expected = match provider {
            CliProvider::Agy
            | CliProvider::Gemini
            | CliProvider::Codex
            | CliProvider::Claude
            | CliProvider::OpenCode
            | CliProvider::Qwen => "Request timed out. Try again or shorten the query.",
            CliProvider::Cursor | CliProvider::Copilot | CliProvider::Amp | CliProvider::Goose => {
                "Request timed out. Try again or start a new chat."
            }
        };
        assert_eq!(provider.timeout_message(), expected, "{provider}");
    }
}

#[test]
fn opencode_turn_streaming() {
    let events = run_json(
        CliProvider::OpenCode,
        &[
            json!({"type": "step_start", "sessionID": "ses_abc123",
                "part": {"type": "step-start", "sessionID": "ses_abc123"}}),
            json!({"type": "tool_use", "sessionID": "ses_abc123", "part": {"type": "tool",
                "tool": "bash", "state": {"status": "completed",
                "input": {"command": "python scripts/poe2_tool.py tree-path --start Ranger"}}}}),
            json!({"type": "step_finish", "sessionID": "ses_abc123", "part": {"type": "step-finish",
                "reason": "tool-calls", "tokens": {"input": 120, "output": 30,
                "cache": {"read": 40, "write": 0}}}}),
            json!({"type": "text", "sessionID": "ses_abc123",
                "part": {"type": "text", "text": "Acrobatics is 12 points away."}}),
            json!({"type": "step_finish", "sessionID": "ses_abc123", "part": {"type": "step-finish",
                "reason": "stop", "tokens": {"input": 80, "output": 20,
                "cache": {"read": 60, "write": 0}}}}),
        ],
        0,
        "",
    );
    assert_eq!(tokens(&events), "Acrobatics is 12 points away.");
    let statuses = statuses(&events);
    assert_eq!(statuses.len(), 1);
    assert!(statuses[0].1.to_lowercase().contains("passive tree path"));
    let (conversation, _, usage, _) = turn_result(&events);
    assert_eq!(conversation, "ses_abc123");
    assert_eq!(usage, Usage::new(200, 50, 100));
}

#[test]
fn opencode_error_event_is_reported_once() {
    let events = run_json(
        CliProvider::OpenCode,
        &[json!({"type": "error", "sessionID": "ses_err", "error": {
            "name": "ProviderAPIError", "data": {"message": "Model not configured"}}})],
        1,
        "boom",
    );
    assert_eq!(
        turn_error(&events),
        ("Model not configured".to_string(), false)
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, StreamEvent::Error { .. }))
            .count(),
        1
    );
    assert!(!has_result(&events));
}

#[test]
fn cursor_turn_streaming_and_duplicate_summary_skip() {
    let events = run_json(
        CliProvider::Cursor,
        &[
            json!({"type": "system", "subtype": "init", "session_id": "cur-99"}),
            json!({"type": "assistant", "timestamp_ms": 1_700_000_001,
                "message": {"role": "assistant", "content": [{"type": "text", "text": "Use "}]}}),
            json!({"type": "assistant", "timestamp_ms": 1_700_000_002,
                "message": {"role": "assistant",
                    "content": [{"type": "text", "text": "Acrobatics."}]}}),
            json!({"type": "assistant",
                "message": {"role": "assistant",
                    "content": [{"type": "text", "text": "Use Acrobatics."}]}}),
            json!({"type": "result", "subtype": "success", "is_error": false,
                "session_id": "cur-99", "result": "Use Acrobatics.",
                "usage": {"input_tokens": 50, "output_tokens": 10}}),
        ],
        0,
        "",
    );
    assert_eq!(tokens(&events), "Use Acrobatics.");
    let (conversation, _, _, _) = turn_result(&events);
    assert_eq!(conversation, "cur-99");
}

#[test]
fn cursor_accepts_the_summary_when_nothing_streamed() {
    let events = run_json(
        CliProvider::Cursor,
        &[json!({"type": "assistant",
            "message": {"role": "assistant", "content": [{"type": "text", "text": "Only"}]}})],
        0,
        "",
    );
    assert_eq!(tokens(&events), "Only");
}

#[test]
fn copilot_amp_goose_turn_streaming() {
    let mut parser = TurnParser::for_provider(CliProvider::Copilot, None);
    let mut out = Vec::new();
    parser.push_chunk("Hello ", &mut out);
    parser.push_chunk("from Copilot", &mut out);
    parser.finish(0, "", &mut out);
    assert_eq!(tokens(&out), "Hello from Copilot");

    let events = run_json(
        CliProvider::Amp,
        &[
            json!({"type": "assistant",
                "message": {"content": [{"type": "text", "text": "Amp response."}]}}),
            json!({"type": "result", "is_error": false, "result": "Amp response."}),
        ],
        0,
        "",
    );
    assert_eq!(tokens(&events), "Amp response.");

    let events = run_json(
        CliProvider::Goose,
        &[json!({"type": "message",
            "message": {"role": "assistant",
                "content": [{"type": "text", "text": "Goose response."}]}})],
        0,
        "",
    );
    assert_eq!(tokens(&events), "Goose response.");
}

#[test]
fn amp_streams_result_text_when_no_deltas_arrived() {
    let events = run_json(
        CliProvider::Amp,
        &[
            json!({"type": "result", "is_error": false, "result": "Full answer",
            "usage": {"input_tokens": 3, "output_tokens": 4, "cache_read_input_tokens": 5}}),
        ],
        0,
        "",
    );
    assert_eq!(tokens(&events), "Full answer");
    let (_, response, usage, streamed) = turn_result(&events);
    assert_eq!(response, "Full answer");
    assert_eq!(usage, Usage::new(3, 4, 5));
    assert!(streamed);
}

#[test]
fn goose_plain_lines_are_tokens() {
    let events = run_lines(CliProvider::Goose, &["plain line".to_string()], 0, "");
    assert_eq!(tokens(&events), "plain line\n");
}

#[test]
fn malformed_lines_never_panic_and_are_skipped() {
    let bad = [
        "",
        "   ",
        "not json",
        "{",
        "{\"type\": 1}",
        "[1,2,3]",
        "null",
        "{\"type\": \"message\", \"message\": 42}",
    ];
    let bad: Vec<String> = bad.iter().map(|line| (*line).to_string()).collect();
    for provider in ALL_PROVIDERS {
        let events = run_lines(provider, &bad, 0, "");
        if provider == CliProvider::Copilot {
            // Copilot emits plain text, so every non-empty line is a token.
            assert_eq!(tokens(&events), bad.concat(), "{provider}");
        } else if provider == CliProvider::Goose {
            assert_eq!(tokens(&events), "not json\n[1,2,3]\nnull\n", "{provider}");
        } else {
            assert_eq!(tokens(&events), "", "{provider}");
        }
        assert!(!has_error(&events), "{provider}");
    }
}

#[test]
fn nonzero_exit_without_stream_reports_an_error_for_every_provider() {
    for provider in ALL_PROVIDERS {
        let events = run_lines(provider, &[], 1, "  boom  ");
        let (message, streamed) = turn_error(&events);
        let label = match provider {
            CliProvider::Agy => "Assistant",
            CliProvider::Gemini | CliProvider::Qwen => "Gemini",
            CliProvider::Codex => "Codex",
            CliProvider::Claude => "Claude",
            CliProvider::OpenCode => "OpenCode",
            CliProvider::Cursor => "Cursor",
            CliProvider::Copilot => "Copilot",
            CliProvider::Amp => "Amp",
            CliProvider::Goose => "Goose",
        };
        assert_eq!(
            message,
            format!("{label} CLI exited with code 1: boom"),
            "{provider}"
        );
        assert!(!streamed, "{provider}");
        assert!(!has_result(&events), "{provider}");
    }
}

#[test]
fn exit_error_truncates_stderr_to_400_characters() {
    let stderr = "x".repeat(500);
    let events = run_lines(CliProvider::Codex, &[], 1, &stderr);
    let (message, _) = turn_error(&events);
    assert_eq!(
        message,
        format!("Codex CLI exited with code 1: {}", "x".repeat(400))
    );
}

#[test]
fn exit_error_is_suppressed_after_streamed_text() {
    let lines = json_lines(&[json!({"type": "stream_event", "event": {
        "type": "content_block_delta", "delta": {"type": "text_delta", "text": "Half"}}})]);
    let events = run_lines(CliProvider::Claude, &lines, 1, "boom");
    assert_eq!(tokens(&events), "Half");
    assert!(!has_error(&events));
}

#[test]
fn codex_pending_message_does_not_repeat_streamed_text() {
    let events = run_json(
        CliProvider::Codex,
        &[
            json!({"type": "agent_message_delta", "delta": "Hi"}),
            json!({"type": "item.completed",
                "item": {"type": "agent_message", "text": "Hi there"}}),
        ],
        0,
        "",
    );
    assert_eq!(tokens(&events), "Hi");
    let (_, response, _, _) = turn_result(&events);
    assert_eq!(response, "Hi");
}

#[test]
fn gemini_finish_without_events_yields_an_empty_result() {
    let events = run_lines(CliProvider::Gemini, &[], 0, "");
    assert_eq!(
        events,
        vec![StreamEvent::TurnResult {
            conversation_id: String::new(),
            response: String::new(),
            usage: Usage::default(),
            streamed_any_delta: false,
        }]
    );
}

#[test]
fn gemini_with_text_but_no_result_yields_no_turn_result() {
    let events = run_json(
        CliProvider::Gemini,
        &[json!({"type": "message", "role": "assistant", "content": "Hi"})],
        0,
        "",
    );
    assert_eq!(tokens(&events), "Hi");
    assert!(!has_result(&events));
}

#[test]
fn parser_handles_a_partial_json_line_across_chunks() {
    let line = json!({"type": "message", "role": "assistant", "content": "Hello"}).to_string();
    let (first, second) = line.split_at(line.len() / 2);
    let mut buffer = LineBuffer::new();
    let mut parser = TurnParser::for_provider(CliProvider::Gemini, None);
    let mut out = Vec::new();
    for line in buffer.push(first.as_bytes()) {
        parser.push_line(&line, &mut out);
    }
    assert!(tokens(&out).is_empty());
    let mut rest = second.as_bytes().to_vec();
    rest.push(b'\n');
    for line in buffer.push(&rest) {
        parser.push_line(&line, &mut out);
    }
    assert_eq!(tokens(&out), "Hello");
}

#[test]
fn line_buffer_keeps_split_utf8_and_partial_lines() {
    let bytes = "çğü".as_bytes();
    let mut buffer = LineBuffer::new();
    assert!(buffer.push(&bytes[..1]).is_empty());
    assert!(buffer.push(&bytes[1..]).is_empty());
    assert_eq!(buffer.finish(), Some("çğü".to_string()));

    let mut buffer = LineBuffer::new();
    assert_eq!(buffer.push(b"hello\nwor"), vec!["hello".to_string()]);
    assert_eq!(buffer.push(b"ld\n"), vec!["world".to_string()]);
    assert_eq!(buffer.finish(), None);
    assert_eq!(buffer.buffered_len(), 0);
}

#[test]
fn line_buffer_is_bounded() {
    assert_eq!(MAX_LINE_BYTES, 16 * 1024 * 1024);
    let mut buffer = LineBuffer::with_limit(8);
    assert!(buffer.push(b"12345678").is_empty());
    assert!(!buffer.take_overflowed());
    assert!(buffer.push(b"9").is_empty());
    assert!(buffer.take_overflowed());
    assert!(!buffer.take_overflowed());
    assert_eq!(buffer.finish(), None);

    let mut buffer = LineBuffer::with_limit(4);
    assert!(buffer.push(b"12345\nok\n").is_empty());
    assert!(buffer.take_overflowed());
}

#[test]
#[should_panic(expected = "line limit must be positive")]
fn line_buffer_rejects_a_zero_limit() {
    let _ = LineBuffer::with_limit(0);
}

#[test]
fn tool_labels_match_the_original_descriptions() {
    assert_eq!(
        describe_tool("search_web", &json!({"query": "x".repeat(80)})),
        format!("Searching web: {}...", "x".repeat(70))
    );
    assert_eq!(
        describe_tool("search_web", &json!({})),
        "Searching live web sources..."
    );
    assert_eq!(
        describe_tool(
            "read_url_content",
            &json!({"url": "https://www.poe2wiki.net/wiki/X"})
        ),
        "Reading page (poe2wiki.net)..."
    );
    assert_eq!(
        describe_tool("read_url_content", &json!({"url": "not a url"})),
        "Reading web page..."
    );
    assert_eq!(
        describe_tool(
            "run_command",
            &json!({"CommandLine": "poa-tool equip-compared"})
        ),
        "Equipping the compared item in the session build..."
    );
    assert_eq!(
        describe_tool("run_command", &json!({"CommandLine": "poa-tool tree-path"})),
        "Calculating passive tree path & point cost..."
    );
    assert_eq!(
        describe_tool(
            "run_command",
            &json!({"CommandLine": "poa-tool tree-nearby"})
        ),
        "Searching PoE 2 Passive Tree (v1.0)..."
    );
    assert_eq!(
        describe_tool(
            "run_command",
            &json!({"CommandLine": "poa-tool wiki-search"})
        ),
        "Querying poe2wiki.net..."
    );
    assert_eq!(
        describe_tool("run_command", &json!({"CommandLine": "poa-tool items"})),
        "Querying poe2wiki.net Cargo database..."
    );
    assert_eq!(
        describe_tool("run_command", &json!({"command": "other"})),
        "Running PoE 2 data tool..."
    );
    assert_eq!(
        describe_tool("mystery", &json!({})),
        "Running tool: mystery..."
    );
}

#[test]
fn turn_parser_dispatches_each_provider() {
    for provider in ALL_PROVIDERS {
        let mut parser = TurnParser::for_provider(provider, None);
        let mut out = Vec::new();
        parser.push_line("{\"type\": \"unknown\"}", &mut out);
        parser.finish(0, "", &mut out);
        if provider == CliProvider::Agy
            || provider == CliProvider::Claude
            || provider == CliProvider::Cursor
        {
            assert!(out.is_empty(), "{provider}");
        } else {
            assert!(has_result(&out), "{provider}");
        }
    }
}
