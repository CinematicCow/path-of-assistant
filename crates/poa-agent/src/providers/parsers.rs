//! Per-provider stream event parsing.
//!
//! Each parser mirrors the event handling of its turn runner in the original
//! `agent.py`: same event names, same field names, same error text.

use serde_json::{Value, json};

use super::events::{
    MAX_BLOCKS_PER_EVENT, StreamEvent, TextCollector, Usage, UsageKeys, array_field, describe_tool,
    first_nonempty, int_field, nonempty_or, object_field, text_field, truncate_chars, truthy,
    value_text,
};
use super::provider::CliProvider;

/// The longest stderr preview in an exit error, in characters.
const STDERR_PREVIEW_CHARS: usize = 400;

/// Shared turn state: conversation, streamed text, fallback text, stop flags.
#[derive(Debug, Default)]
struct TurnState {
    conversation_id: String,
    streamed_any_delta: bool,
    collected_text: TextCollector,
    /// A terminal event ended the turn; `finish` does nothing more.
    done: bool,
    /// The reader loop stopped after a result; `finish` still emits the result.
    stopped_reading: bool,
}

impl TurnState {
    /// State starting from a stored conversation ID.
    fn new(conversation_id: Option<&str>) -> Self {
        let mut state = Self::default();
        if let Some(id) = conversation_id {
            state.set_conversation_id(id);
        }
        state
    }

    /// Keep a non-empty trimmed conversation ID.
    fn set_conversation_id(&mut self, value: &str) {
        let value = value.trim();
        if !value.is_empty() {
            self.conversation_id = value.to_string();
        }
        debug_assert_eq!(self.conversation_id, self.conversation_id.trim());
    }

    /// Emit a token and remember it for the final response.
    fn push_token(&mut self, text: &str, out: &mut Vec<StreamEvent>) {
        if text.is_empty() {
            return;
        }
        self.streamed_any_delta = true;
        self.collected_text.push(text);
        out.push(StreamEvent::token(text));
        debug_assert!(self.streamed_any_delta);
    }

    /// An error event carrying the current stream state.
    fn error_event(&self, message: String) -> StreamEvent {
        debug_assert!(!message.is_empty());
        StreamEvent::error(message, self.streamed_any_delta)
    }

    /// A terminal result event; marks the turn done.
    fn result_event(&mut self, response: String, usage: Usage) -> StreamEvent {
        self.done = true;
        debug_assert!(self.done);
        StreamEvent::TurnResult {
            conversation_id: self.conversation_id.clone(),
            response,
            usage,
            streamed_any_delta: self.streamed_any_delta,
        }
    }

    /// True when no further line should be handled.
    fn reading_stopped(&self) -> bool {
        self.done || self.stopped_reading
    }
}

/// Parse a JSON object line. Non-object and malformed lines give `None`.
fn parse_json_line(line: &str) -> Option<Value> {
    let line = line.trim();
    if line.is_empty() || !line.starts_with('{') {
        return None;
    }
    serde_json::from_str(line).ok()
}

/// The CLI prefix used in error messages, matching the original runners.
fn cli_label(provider: CliProvider) -> &'static str {
    match provider {
        CliProvider::Agy => "Assistant",
        CliProvider::Gemini | CliProvider::Qwen => "Gemini",
        CliProvider::Codex => "Codex",
        CliProvider::Claude => "Claude",
        CliProvider::OpenCode => "OpenCode",
        CliProvider::Cursor => "Cursor",
        CliProvider::Copilot => "Copilot",
        CliProvider::Amp => "Amp",
        CliProvider::Goose => "Goose",
    }
}

/// Emit the nonzero-exit error unless text already streamed. Returns true when emitted.
fn push_exit_error(
    state: &mut TurnState,
    provider: CliProvider,
    exit_code: i32,
    stderr: &str,
    out: &mut Vec<StreamEvent>,
) -> bool {
    if exit_code == 0 || state.streamed_any_delta {
        return false;
    }
    let label = cli_label(provider);
    let preview = truncate_chars(stderr.trim(), STDERR_PREVIEW_CHARS);
    out.push(state.error_event(format!(
        "{label} CLI exited with code {exit_code}: {preview}"
    )));
    state.done = true;
    true
}

/// The tool parameters for a shell command.
fn command_params(command: &str) -> Value {
    json!({ "CommandLine": command })
}

/// The first field that is truthy, else the second, else null.
fn preferred_field<'a>(value: &'a Value, first: &str, second: &str) -> &'a Value {
    let primary = value.get(first).unwrap_or(&Value::Null);
    if truthy(primary) {
        primary
    } else {
        value.get(second).unwrap_or(&Value::Null)
    }
}

/// A CLI error message from an `error` field that may be an object or a scalar.
fn cli_error_message(error: &Value, event: &Value, fallback: &str) -> String {
    if error.is_object() {
        return nonempty_or(&text_field(error, "message"), fallback);
    }
    first_nonempty(&[value_text(error), text_field(event, "message")], fallback)
}

/// `agy` stream-json parser: init, step_update, result.
#[derive(Debug)]
pub struct AgyParser {
    state: TurnState,
}

impl AgyParser {
    /// Start a turn, resuming `conversation_id` when given.
    pub fn new(conversation_id: Option<&str>) -> Self {
        Self {
            state: TurnState::new(conversation_id),
        }
    }

    /// Handle one output line.
    pub fn push_line(&mut self, line: &str, out: &mut Vec<StreamEvent>) {
        if self.state.reading_stopped() {
            return;
        }
        let Some(event) = parse_json_line(line) else {
            return;
        };
        match text_field(&event, "event").as_str() {
            "init" => self
                .state
                .set_conversation_id(&text_field(&event, "conversation_id")),
            "step_update" => self.push_step_update(&event, out),
            "result" => self.push_result(&event, out),
            _ => {}
        }
    }

    /// Text deltas and active tool steps.
    fn push_step_update(&mut self, event: &Value, out: &mut Vec<StreamEvent>) {
        let step = object_field(event, "step_update");
        match text_field(step, "step_type").as_str() {
            "agent_response" => {
                let delta = text_field(step, "text_delta");
                self.state.push_token(&delta, out);
            }
            "tool" if text_field(step, "state") == "ACTIVE" => {
                let name = nonempty_or(&text_field(step, "tool_name"), "tool");
                let info = object_field(step, "tool_info");
                let params = info.get("parameters").unwrap_or(&Value::Null);
                let label = describe_tool(&name, params);
                out.push(StreamEvent::status(name, label));
            }
            _ => {}
        }
    }

    /// Final result or error.
    fn push_result(&mut self, event: &Value, out: &mut Vec<StreamEvent>) {
        let result = object_field(event, "result");
        self.state
            .set_conversation_id(&text_field(result, "conversation_id"));
        if text_field(result, "status") == "ERROR" {
            let message = nonempty_or(
                &text_field(result, "error"),
                "Assistant CLI returned an error.",
            );
            out.push(self.state.error_event(message));
            self.state.done = true;
            return;
        }
        let usage = Usage::from_json(result.get("usage"), UsageKeys::AGY);
        let response = text_field(result, "response");
        out.push(self.state.result_event(response, usage));
    }

    /// Emit a nonzero-exit error when nothing streamed.
    pub fn finish(&mut self, exit_code: i32, stderr: &str, out: &mut Vec<StreamEvent>) {
        if self.state.done {
            return;
        }
        push_exit_error(&mut self.state, CliProvider::Agy, exit_code, stderr, out);
    }
}

/// Gemini and Qwen stream-json parser: init, message, tool_use, error, result.
#[derive(Debug)]
pub struct GeminiParser {
    state: TurnState,
}

impl GeminiParser {
    /// Start a turn, resuming `conversation_id` when given.
    pub fn new(conversation_id: Option<&str>) -> Self {
        Self {
            state: TurnState::new(conversation_id),
        }
    }

    /// Handle one output line.
    pub fn push_line(&mut self, line: &str, out: &mut Vec<StreamEvent>) {
        if self.state.reading_stopped() {
            return;
        }
        let Some(event) = parse_json_line(line) else {
            return;
        };
        match text_field(&event, "type").as_str() {
            "init" => self
                .state
                .set_conversation_id(&text_field(&event, "session_id")),
            "message" => {
                if text_field(&event, "role") == "assistant" {
                    let chunk = text_field(&event, "content");
                    self.state.push_token(&chunk, out);
                }
            }
            "tool_use" => {
                let name = first_nonempty(
                    &[text_field(&event, "tool_name"), text_field(&event, "name")],
                    "tool",
                );
                let params = event
                    .get("parameters")
                    .filter(|params| params.is_object())
                    .unwrap_or(&Value::Null);
                let label = describe_tool(&name, params);
                out.push(StreamEvent::status(name, label));
            }
            "error" => {
                let message = first_nonempty(
                    &[text_field(&event, "message"), text_field(&event, "error")],
                    "Gemini CLI returned an error.",
                );
                out.push(self.state.error_event(message));
                self.state.done = true;
            }
            "result" => self.push_result(&event, out),
            _ => {}
        }
    }

    /// Final result with usage, or a status error.
    fn push_result(&mut self, event: &Value, out: &mut Vec<StreamEvent>) {
        self.state
            .set_conversation_id(&text_field(event, "session_id"));
        if text_field(event, "status").to_lowercase() == "error" {
            let message = nonempty_or(&text_field(event, "error"), "Gemini CLI returned an error.");
            out.push(self.state.error_event(message));
            self.state.done = true;
            return;
        }
        let stats = preferred_field(event, "stats", "usage");
        let usage = Usage::from_json(Some(stats), UsageKeys::GEMINI);
        let response = text_field(event, "response");
        let response = if response.is_empty() {
            self.state.collected_text.as_str().to_string()
        } else {
            response
        };
        out.push(self.state.result_event(response, usage));
    }

    /// Emit an exit error, or an empty result when the CLI said nothing.
    pub fn finish(&mut self, exit_code: i32, stderr: &str, out: &mut Vec<StreamEvent>) {
        if self.state.done {
            return;
        }
        if push_exit_error(&mut self.state, CliProvider::Gemini, exit_code, stderr, out) {
            return;
        }
        if self.state.collected_text.is_empty() && exit_code == 0 {
            out.push(self.state.result_event(String::new(), Usage::default()));
        }
    }
}

/// Codex JSONL parser: item deltas, item lifecycle, turn completion.
#[derive(Debug, Default)]
pub struct CodexParser {
    state: TurnState,
    pending_message: String,
    usage: Usage,
}

impl CodexParser {
    /// Start a stateless turn.
    pub fn new() -> Self {
        Self::default()
    }

    /// Handle one output line.
    pub fn push_line(&mut self, line: &str, out: &mut Vec<StreamEvent>) {
        if self.state.reading_stopped() {
            return;
        }
        let Some(event) = parse_json_line(line) else {
            return;
        };
        match text_field(&event, "type").as_str() {
            "item.delta" | "agent_message_delta" => {
                let delta = text_field(&event, "delta");
                self.state.push_token(&delta, out);
            }
            "item.started" => self.push_item_started(&event, out),
            "item.completed" => {
                let item = object_field(&event, "item");
                if text_field(item, "type") == "agent_message" {
                    let text = text_field(item, "text");
                    if !text.is_empty() {
                        self.pending_message = text;
                    }
                }
            }
            "turn.completed" => {
                let usage = object_field(&event, "usage");
                self.usage = Usage::from_json(Some(usage), UsageKeys::CODEX);
            }
            "turn.failed" | "error" => {
                let error = event.get("error").unwrap_or(&Value::Null);
                let message = cli_error_message(error, &event, "Codex CLI returned an error.");
                out.push(self.state.error_event(message));
                self.state.done = true;
            }
            _ => {}
        }
    }

    /// Tool statuses for command execution and web search.
    fn push_item_started(&mut self, event: &Value, out: &mut Vec<StreamEvent>) {
        let item = object_field(event, "item");
        match text_field(item, "type").as_str() {
            "command_execution" => {
                let params = command_params(&text_field(item, "command"));
                let label = describe_tool("run_command", &params);
                out.push(StreamEvent::status("run_command", label));
            }
            "web_search" => {
                let query = text_field(item, "query");
                let label = if query.is_empty() {
                    "Searching web...".to_string()
                } else {
                    format!("Searching web: {}...", truncate_chars(&query, 60))
                };
                out.push(StreamEvent::status("search_web", label));
            }
            _ => {}
        }
    }

    /// Emit the last progress message when nothing streamed, then the result.
    pub fn finish(&mut self, exit_code: i32, stderr: &str, out: &mut Vec<StreamEvent>) {
        if self.state.done {
            return;
        }
        if push_exit_error(&mut self.state, CliProvider::Codex, exit_code, stderr, out) {
            return;
        }
        let pending = core::mem::take(&mut self.pending_message);
        if !pending.is_empty() && !self.state.streamed_any_delta {
            self.state.push_token(&pending, out);
        }
        let response = self.state.collected_text.as_str().to_string();
        out.push(self.state.result_event(response, self.usage));
    }
}

/// Claude stream-json parser: system init, partial deltas, tool blocks, result.
#[derive(Debug)]
pub struct ClaudeParser {
    state: TurnState,
    /// A new content block started after text; its first delta needs a separator.
    new_block: bool,
}

impl ClaudeParser {
    /// Start a turn, resuming `conversation_id` when given.
    pub fn new(conversation_id: Option<&str>) -> Self {
        Self {
            state: TurnState::new(conversation_id),
            new_block: false,
        }
    }

    /// Handle one output line.
    pub fn push_line(&mut self, line: &str, out: &mut Vec<StreamEvent>) {
        if self.state.reading_stopped() {
            return;
        }
        let Some(event) = parse_json_line(line) else {
            return;
        };
        match text_field(&event, "type").as_str() {
            "system" => {
                if text_field(&event, "subtype") == "init" {
                    self.state
                        .set_conversation_id(&text_field(&event, "session_id"));
                }
            }
            "stream_event" => self.push_stream_event(&event, out),
            "assistant" => self.push_assistant(&event, out),
            "result" => self.push_result(&event, out),
            _ => {}
        }
    }

    /// Partial text deltas, separated when a new block follows earlier text.
    fn push_stream_event(&mut self, event: &Value, out: &mut Vec<StreamEvent>) {
        let inner = object_field(event, "event");
        match text_field(inner, "type").as_str() {
            "content_block_start" => {
                // Text before and after a tool call arrives as separate blocks.
                self.new_block = !self.state.collected_text.is_empty();
            }
            "content_block_delta" => {
                let delta = object_field(inner, "delta");
                if text_field(delta, "type") != "text_delta" {
                    return;
                }
                let mut chunk = text_field(delta, "text");
                if chunk.is_empty() {
                    return;
                }
                if self.new_block {
                    chunk = format!("\n\n{chunk}");
                    self.new_block = false;
                }
                self.state.push_token(&chunk, out);
            }
            _ => {}
        }
    }

    /// Tool-use statuses, with names normalized for the label.
    fn push_assistant(&mut self, event: &Value, out: &mut Vec<StreamEvent>) {
        let message = object_field(event, "message");
        for block in array_field(message, "content")
            .iter()
            .take(MAX_BLOCKS_PER_EVENT)
        {
            if !block.is_object() || text_field(block, "type") != "tool_use" {
                continue;
            }
            let name = nonempty_or(&text_field(block, "name"), "tool");
            let input = block
                .get("input")
                .filter(|input| input.is_object())
                .cloned()
                .unwrap_or(Value::Null);
            let (normalized, params) = match name.to_lowercase().as_str() {
                "bash" => (
                    "run_command".to_string(),
                    command_params(&text_field(&input, "command")),
                ),
                "websearch" => ("search_web".to_string(), input),
                "webfetch" => ("read_url_content".to_string(), input),
                _ => (name.clone(), input),
            };
            let label = describe_tool(&normalized, &params);
            out.push(StreamEvent::status(name, label));
        }
    }

    /// Final result with usage, or an execution error.
    fn push_result(&mut self, event: &Value, out: &mut Vec<StreamEvent>) {
        self.state
            .set_conversation_id(&text_field(event, "session_id"));
        let failed = truthy(event.get("is_error").unwrap_or(&Value::Null))
            || text_field(event, "subtype") == "error_during_execution";
        if failed {
            let message = nonempty_or(
                &text_field(event, "result"),
                "Claude CLI returned an error.",
            );
            out.push(self.state.error_event(message));
            self.state.done = true;
            return;
        }
        let usage = Usage::from_json(event.get("usage"), UsageKeys::CACHE_READ_INPUT);
        let response = text_field(event, "result");
        let response = if response.is_empty() {
            self.state.collected_text.as_str().to_string()
        } else {
            response
        };
        out.push(self.state.result_event(response, usage));
    }

    /// Emit a nonzero-exit error when nothing streamed.
    pub fn finish(&mut self, exit_code: i32, stderr: &str, out: &mut Vec<StreamEvent>) {
        if self.state.done {
            return;
        }
        push_exit_error(&mut self.state, CliProvider::Claude, exit_code, stderr, out);
    }
}

/// OpenCode JSON parser: text, tool_use, step_finish usage, error.
#[derive(Debug)]
pub struct OpenCodeParser {
    state: TurnState,
    usage: Usage,
}

impl OpenCodeParser {
    /// Start a turn, resuming `conversation_id` when given.
    pub fn new(conversation_id: Option<&str>) -> Self {
        Self {
            state: TurnState::new(conversation_id),
            usage: Usage::default(),
        }
    }

    /// Handle one output line.
    pub fn push_line(&mut self, line: &str, out: &mut Vec<StreamEvent>) {
        if self.state.reading_stopped() {
            return;
        }
        let Some(event) = parse_json_line(line) else {
            return;
        };
        let part = object_field(&event, "part");
        let session_id = first_nonempty(
            &[
                text_field(&event, "sessionID"),
                text_field(&event, "session_id"),
                text_field(part, "sessionID"),
            ],
            "",
        );
        self.state.set_conversation_id(&session_id);
        match text_field(&event, "type").as_str() {
            "text" => {
                let mut chunk = text_field(part, "text");
                if chunk.is_empty() {
                    chunk = text_field(&event, "text");
                }
                self.state.push_token(&chunk, out);
            }
            "tool_use" => self.push_tool_use(&event, part, out),
            "step_finish" => self.push_step_finish(part),
            "error" => {
                let error = event.get("error").unwrap_or(&Value::Null);
                let message = if error.is_object() {
                    let data = object_field(error, "data");
                    first_nonempty(
                        &[
                            text_field(data, "message"),
                            text_field(error, "message"),
                            text_field(error, "name"),
                        ],
                        "OpenCode CLI returned an error.",
                    )
                } else {
                    first_nonempty(
                        &[value_text(error), text_field(&event, "message")],
                        "OpenCode CLI returned an error.",
                    )
                };
                out.push(self.state.error_event(message));
                self.state.done = true;
            }
            _ => {}
        }
    }

    /// Tool status with normalized names.
    fn push_tool_use(&mut self, event: &Value, part: &Value, out: &mut Vec<StreamEvent>) {
        let name = first_nonempty(
            &[text_field(part, "tool"), text_field(event, "tool")],
            "tool",
        );
        let tool_state = object_field(part, "state");
        let input = tool_state
            .get("input")
            .filter(|input| input.is_object())
            .cloned()
            .unwrap_or(Value::Null);
        let (normalized, params) = match name.to_lowercase().as_str() {
            "bash" | "shell" => (
                "run_command".to_string(),
                command_params(&text_field(&input, "command")),
            ),
            "webfetch" | "web_fetch" => (
                "read_url_content".to_string(),
                json!({ "url": text_field(&input, "url") }),
            ),
            "websearch" | "web_search" => (
                "search_web".to_string(),
                json!({ "query": text_field(&input, "query") }),
            ),
            _ => (name.clone(), input),
        };
        let label = describe_tool(&normalized, &params);
        out.push(StreamEvent::status(name, label));
    }

    /// Accumulate token usage from one finished step.
    fn push_step_finish(&mut self, part: &Value) {
        let tokens = object_field(part, "tokens");
        let cache = object_field(tokens, "cache");
        let step = Usage::new(
            int_field(tokens, "input"),
            int_field(tokens, "output"),
            int_field(cache, "read"),
        );
        self.usage.add(step);
    }

    /// Emit an exit error, else the result with accumulated usage.
    pub fn finish(&mut self, exit_code: i32, stderr: &str, out: &mut Vec<StreamEvent>) {
        if self.state.done {
            return;
        }
        if push_exit_error(
            &mut self.state,
            CliProvider::OpenCode,
            exit_code,
            stderr,
            out,
        ) {
            return;
        }
        let response = self.state.collected_text.as_str().to_string();
        out.push(self.state.result_event(response, self.usage));
    }
}

/// Cursor stream-json parser: init, assistant text, tool calls, result.
#[derive(Debug)]
pub struct CursorParser {
    state: TurnState,
}

impl CursorParser {
    /// Start a turn, resuming `conversation_id` when given.
    pub fn new(conversation_id: Option<&str>) -> Self {
        Self {
            state: TurnState::new(conversation_id),
        }
    }

    /// Handle one output line.
    pub fn push_line(&mut self, line: &str, out: &mut Vec<StreamEvent>) {
        if self.state.reading_stopped() {
            return;
        }
        let Some(event) = parse_json_line(line) else {
            return;
        };
        match text_field(&event, "type").as_str() {
            "system" => {
                if text_field(&event, "subtype") == "init" {
                    self.state
                        .set_conversation_id(&text_field(&event, "session_id"));
                }
            }
            "assistant" => {
                // Partial chunks carry timestamp_ms; the final summary repeats them.
                if self.state.streamed_any_delta && event.get("timestamp_ms").is_none() {
                    return;
                }
                self.push_assistant(&event, out);
            }
            "tool_call" => {
                if text_field(&event, "subtype") == "started" {
                    let tool_call = object_field(&event, "tool_call");
                    let name = tool_call
                        .as_object()
                        .and_then(|map| map.keys().next())
                        .cloned()
                        .unwrap_or_else(|| "tool".to_string());
                    let label = describe_tool(&name, &Value::Null);
                    out.push(StreamEvent::status(name, label));
                }
            }
            "result" => self.push_result(&event, out),
            _ => {}
        }
    }

    /// Text blocks of one assistant message.
    fn push_assistant(&mut self, event: &Value, out: &mut Vec<StreamEvent>) {
        let message = object_field(event, "message");
        for block in array_field(message, "content")
            .iter()
            .take(MAX_BLOCKS_PER_EVENT)
        {
            if !block.is_object() || text_field(block, "type") != "text" {
                continue;
            }
            let chunk = text_field(block, "text");
            self.state.push_token(&chunk, out);
        }
    }

    /// Final result with usage, or an execution error.
    fn push_result(&mut self, event: &Value, out: &mut Vec<StreamEvent>) {
        self.state
            .set_conversation_id(&text_field(event, "session_id"));
        let failed = truthy(event.get("is_error").unwrap_or(&Value::Null))
            || text_field(event, "subtype") == "error";
        if failed {
            let message = nonempty_or(
                &text_field(event, "result"),
                "Cursor CLI returned an error.",
            );
            out.push(self.state.error_event(message));
            self.state.done = true;
            return;
        }
        let usage = Usage::from_json(event.get("usage"), UsageKeys::CACHE_READ_INPUT);
        let response = text_field(event, "result");
        let response = if response.is_empty() {
            self.state.collected_text.as_str().to_string()
        } else {
            response
        };
        out.push(self.state.result_event(response, usage));
    }

    /// Emit a nonzero-exit error when nothing streamed.
    pub fn finish(&mut self, exit_code: i32, stderr: &str, out: &mut Vec<StreamEvent>) {
        if self.state.done {
            return;
        }
        push_exit_error(&mut self.state, CliProvider::Cursor, exit_code, stderr, out);
    }
}

/// Copilot plain-text parser: every chunk is a token.
#[derive(Debug, Default)]
pub struct CopilotParser {
    state: TurnState,
}

impl CopilotParser {
    /// Start a turn.
    pub fn new() -> Self {
        Self::default()
    }

    /// Handle one raw output chunk.
    pub fn push_chunk(&mut self, chunk: &str, out: &mut Vec<StreamEvent>) {
        if self.state.reading_stopped() {
            return;
        }
        self.state.push_token(chunk, out);
    }

    /// Handle one line; Copilot output has no structure, so it is a chunk.
    pub fn push_line(&mut self, line: &str, out: &mut Vec<StreamEvent>) {
        self.push_chunk(line, out);
    }

    /// Emit an exit error, else the result with the collected text.
    pub fn finish(&mut self, exit_code: i32, stderr: &str, out: &mut Vec<StreamEvent>) {
        if self.state.done {
            return;
        }
        if push_exit_error(
            &mut self.state,
            CliProvider::Copilot,
            exit_code,
            stderr,
            out,
        ) {
            return;
        }
        let response = self.state.collected_text.as_str().to_string();
        out.push(self.state.result_event(response, Usage::default()));
    }
}

/// Amp stream-json parser: assistant blocks, result, error.
#[derive(Debug, Default)]
pub struct AmpParser {
    state: TurnState,
    usage: Usage,
}

impl AmpParser {
    /// Start a turn.
    pub fn new() -> Self {
        Self::default()
    }

    /// Handle one output line.
    pub fn push_line(&mut self, line: &str, out: &mut Vec<StreamEvent>) {
        if self.state.reading_stopped() {
            return;
        }
        let Some(event) = parse_json_line(line) else {
            return;
        };
        match text_field(&event, "type").as_str() {
            "assistant" => self.push_assistant(&event, out),
            "result" => self.push_result(&event, out),
            "error" => {
                let message = first_nonempty(
                    &[text_field(&event, "message"), text_field(&event, "error")],
                    "Amp CLI returned an error.",
                );
                out.push(self.state.error_event(message));
                self.state.done = true;
            }
            _ => {}
        }
    }

    /// Text and tool-use blocks.
    fn push_assistant(&mut self, event: &Value, out: &mut Vec<StreamEvent>) {
        let message = object_field(event, "message");
        for block in array_field(message, "content")
            .iter()
            .take(MAX_BLOCKS_PER_EVENT)
        {
            if !block.is_object() {
                continue;
            }
            match text_field(block, "type").as_str() {
                "text" => {
                    let chunk = text_field(block, "text");
                    self.state.push_token(&chunk, out);
                }
                "tool_use" => {
                    let name = nonempty_or(&text_field(block, "name"), "tool");
                    let input = block
                        .get("input")
                        .filter(|input| input.is_object())
                        .cloned()
                        .unwrap_or(Value::Null);
                    let (normalized, params) =
                        if matches!(name.to_lowercase().as_str(), "bash" | "shell") {
                            let mut command = text_field(&input, "command");
                            if command.is_empty() {
                                command = text_field(&input, "cmd");
                            }
                            ("run_command".to_string(), command_params(&command))
                        } else {
                            (name.clone(), input)
                        };
                    let label = describe_tool(&normalized, &params);
                    out.push(StreamEvent::status(name, label));
                }
                _ => {}
            }
        }
    }

    /// Usage and result text. Stops reading; `finish` emits the result.
    fn push_result(&mut self, event: &Value, out: &mut Vec<StreamEvent>) {
        let failed = truthy(event.get("is_error").unwrap_or(&Value::Null))
            || text_field(event, "subtype") == "error_during_execution";
        if failed {
            let message = first_nonempty(
                &[text_field(event, "result"), text_field(event, "error")],
                "Amp CLI returned an error.",
            );
            out.push(self.state.error_event(message));
            self.state.done = true;
            return;
        }
        let usage = object_field(event, "usage");
        self.usage = Usage::from_json(Some(usage), UsageKeys::CACHE_READ_INPUT);
        let result_text = text_field(event, "result");
        if !result_text.is_empty() && !self.state.streamed_any_delta {
            self.state.push_token(&result_text, out);
        }
        self.state.stopped_reading = true;
    }

    /// Emit an exit error, else the result with usage.
    pub fn finish(&mut self, exit_code: i32, stderr: &str, out: &mut Vec<StreamEvent>) {
        if self.state.done {
            return;
        }
        if push_exit_error(&mut self.state, CliProvider::Amp, exit_code, stderr, out) {
            return;
        }
        let response = self.state.collected_text.as_str().to_string();
        out.push(self.state.result_event(response, self.usage));
    }
}

/// Goose stream-json parser: plain lines, message blocks, error.
#[derive(Debug, Default)]
pub struct GooseParser {
    state: TurnState,
}

impl GooseParser {
    /// Start a turn.
    pub fn new() -> Self {
        Self::default()
    }

    /// Handle one output line.
    pub fn push_line(&mut self, line: &str, out: &mut Vec<StreamEvent>) {
        if self.state.reading_stopped() {
            return;
        }
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        if !line.starts_with('{') {
            let text = format!("{line}\n");
            self.state.push_token(&text, out);
            return;
        }
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            return;
        };
        match text_field(&event, "type").as_str() {
            "message" => self.push_message(&event, out),
            "error" => {
                let message = first_nonempty(
                    &[text_field(&event, "error"), text_field(&event, "message")],
                    "Goose CLI returned an error.",
                );
                out.push(self.state.error_event(message));
                self.state.done = true;
            }
            _ => {}
        }
    }

    /// Assistant text and tool requests.
    fn push_message(&mut self, event: &Value, out: &mut Vec<StreamEvent>) {
        let message = object_field(event, "message");
        if text_field(message, "role") != "assistant" {
            return;
        }
        for item in array_field(message, "content")
            .iter()
            .take(MAX_BLOCKS_PER_EVENT)
        {
            if !item.is_object() {
                continue;
            }
            match text_field(item, "type").as_str() {
                "text" => {
                    let chunk = text_field(item, "text");
                    self.state.push_token(&chunk, out);
                }
                "toolRequest" => {
                    let tool_call = object_field(item, "toolCall");
                    let value = object_field(tool_call, "value");
                    let name = nonempty_or(&text_field(value, "name"), "tool");
                    let label = describe_tool(&name, &Value::Null);
                    out.push(StreamEvent::status(name, label));
                }
                _ => {}
            }
        }
    }

    /// Emit an exit error, else the result with the collected text.
    pub fn finish(&mut self, exit_code: i32, stderr: &str, out: &mut Vec<StreamEvent>) {
        if self.state.done {
            return;
        }
        if push_exit_error(&mut self.state, CliProvider::Goose, exit_code, stderr, out) {
            return;
        }
        let response = self.state.collected_text.as_str().to_string();
        out.push(self.state.result_event(response, Usage::default()));
    }
}

/// One parser per provider, for the chat turn loop.
#[derive(Debug)]
pub enum TurnParser {
    Agy(AgyParser),
    Gemini(GeminiParser),
    Codex(CodexParser),
    Claude(ClaudeParser),
    OpenCode(OpenCodeParser),
    Cursor(CursorParser),
    Copilot(CopilotParser),
    Amp(AmpParser),
    Goose(GooseParser),
}

impl TurnParser {
    /// The parser for one provider. Qwen shares the Gemini stream.
    pub fn for_provider(provider: CliProvider, conversation_id: Option<&str>) -> Self {
        match provider {
            CliProvider::Agy => Self::Agy(AgyParser::new(conversation_id)),
            CliProvider::Gemini | CliProvider::Qwen => {
                Self::Gemini(GeminiParser::new(conversation_id))
            }
            CliProvider::Codex => Self::Codex(CodexParser::new()),
            CliProvider::Claude => Self::Claude(ClaudeParser::new(conversation_id)),
            CliProvider::OpenCode => Self::OpenCode(OpenCodeParser::new(conversation_id)),
            CliProvider::Cursor => Self::Cursor(CursorParser::new(conversation_id)),
            CliProvider::Copilot => Self::Copilot(CopilotParser::new()),
            CliProvider::Amp => Self::Amp(AmpParser::new()),
            CliProvider::Goose => Self::Goose(GooseParser::new()),
        }
    }

    /// Handle one output line.
    pub fn push_line(&mut self, line: &str, out: &mut Vec<StreamEvent>) {
        match self {
            Self::Agy(parser) => parser.push_line(line, out),
            Self::Gemini(parser) => parser.push_line(line, out),
            Self::Codex(parser) => parser.push_line(line, out),
            Self::Claude(parser) => parser.push_line(line, out),
            Self::OpenCode(parser) => parser.push_line(line, out),
            Self::Cursor(parser) => parser.push_line(line, out),
            Self::Copilot(parser) => parser.push_line(line, out),
            Self::Amp(parser) => parser.push_line(line, out),
            Self::Goose(parser) => parser.push_line(line, out),
        }
    }

    /// Handle one raw chunk. Only Copilot is chunk-based; others treat it as a line.
    pub fn push_chunk(&mut self, chunk: &str, out: &mut Vec<StreamEvent>) {
        match self {
            Self::Copilot(parser) => parser.push_chunk(chunk, out),
            other => other.push_line(chunk, out),
        }
    }

    /// Report process exit and flush any final result.
    pub fn finish(&mut self, exit_code: i32, stderr: &str, out: &mut Vec<StreamEvent>) {
        match self {
            Self::Agy(parser) => parser.finish(exit_code, stderr, out),
            Self::Gemini(parser) => parser.finish(exit_code, stderr, out),
            Self::Codex(parser) => parser.finish(exit_code, stderr, out),
            Self::Claude(parser) => parser.finish(exit_code, stderr, out),
            Self::OpenCode(parser) => parser.finish(exit_code, stderr, out),
            Self::Cursor(parser) => parser.finish(exit_code, stderr, out),
            Self::Copilot(parser) => parser.finish(exit_code, stderr, out),
            Self::Amp(parser) => parser.finish(exit_code, stderr, out),
            Self::Goose(parser) => parser.finish(exit_code, stderr, out),
        }
    }
}
