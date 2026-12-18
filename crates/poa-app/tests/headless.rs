//! Headless integration tests for the PoA app shell.
//!
//! Each test drives the real app specification through `App::headless_runtime`, so the
//! bundled fonts, icons, strict keys and the worker bridge behave as on the desktop.

#![forbid(unsafe_code)]

use std::time::Duration;

use poa_app::state::{
    AppState, ComparisonSummary, ComparisonVerdict, MAX_MESSAGE_CHARS, MessageRole, SessionSummary,
    scene_empty, scene_sample,
};
use poa_app::{icons, theme};
use rune::memo::MemoVerifyMode;
use rune::{Env, Key, KeyEvent, Runtime};

/// Main window size in points.
const SIZE: (f32, f32) = (1180.0, 820.0);
/// One 60 Hz frame.
const DT: f64 = 1.0 / 60.0;
/// Pause between frames while a worker streams.
const FRAME_PAUSE: Duration = Duration::from_millis(5);
/// Frame budget for one demo reply: 120 tokens at 6 ms each fit well inside.
const MAX_WAIT_FRAMES: usize = 400;

/// A strict-keys runtime with the first frame committed.
fn runtime() -> Runtime<AppState> {
    let mut rt = poa_app::app()
        .strict_keys(true)
        .headless_runtime(SIZE, Env::default());
    rt.verify_memos(MemoVerifyMode::STRICT);
    rt.frame(0.0);
    rt
}

/// Steps frames until `done` holds; returns whether it held inside the frame budget.
fn wait_until(
    rt: &mut Runtime<AppState>,
    mut done: impl FnMut(&Runtime<AppState>) -> bool,
) -> bool {
    for _ in 0..MAX_WAIT_FRAMES {
        if done(rt) {
            return true;
        }
        std::thread::sleep(FRAME_PAUSE);
        rt.frame(DT);
    }
    done(rt)
}

/// Current text of one chat message, empty when the message is gone.
fn message_text(rt: &Runtime<AppState>, id: u64) -> String {
    rt.state
        .chat
        .messages
        .iter()
        .find(|message| message.id == id)
        .map(|message| message.content.clone())
        .unwrap_or_default()
}

/// Types text into the focused field one grapheme at a time.
fn type_text(rt: &mut Runtime<AppState>, text: &str) {
    for ch in text.chars() {
        rt.key(KeyEvent::from(Key::Text(ch.to_string())));
        rt.frame(DT);
    }
}

/// Focuses the composer, types a prompt and submits it with Return.
fn send_prompt(rt: &mut Runtime<AppState>, prompt: &str) {
    rt.click("composer-input");
    type_text(rt, prompt);
    assert_eq!(
        rt.state.chat.composer.text, prompt,
        "the composer holds the typed prompt"
    );
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(DT);
    assert!(
        rt.state.chat.streaming().is_some(),
        "the demo reply starts streaming"
    );
}

#[test]
fn both_scenes_build_headlessly_with_strict_keys() {
    let mut rt = runtime();
    assert!(rt.is_strict_keys());

    rt.update(|s, _| scene_empty(s));
    rt.frame(DT);
    assert!(rt.find("sidebar").is_some());
    assert!(rt.find("chat-hero").is_some());
    assert!(rt.find("build-empty").is_some());
    assert!(rt.find("paperdoll-panel").is_none());
    assert!(
        rt.duplicate_keys().is_empty(),
        "duplicate keys: {:?}",
        rt.duplicate_keys()
    );

    rt.update(|s, _| scene_sample(s));
    rt.frame(DT);
    assert!(rt.find("session-3").is_some());
    assert!(rt.find("paperdoll-panel").is_some());
    assert!(rt.find("stats-strip").is_some());
    assert!(rt.find("chat-messages").is_some());
    assert!(
        rt.duplicate_keys().is_empty(),
        "duplicate keys: {:?}",
        rt.duplicate_keys()
    );
    assert!(
        rt.stale_memo_reuses().is_empty(),
        "stale memos: {:?}",
        rt.stale_memo_reuses()
    );
}

#[test]
fn clicking_a_session_row_selects_it() {
    let mut rt = runtime();
    rt.update(|s, _| scene_sample(s));
    rt.frame(DT);
    assert_eq!(rt.state.sessions.active_session, Some(3));

    rt.click("session-2");
    assert_eq!(rt.state.sessions.active_session, Some(2));
    assert_eq!(rt.state.sessions.active_title(), "Ranger leveling plan");

    rt.click("session-5");
    assert_eq!(rt.state.sessions.active_session, Some(5));
    assert_eq!(rt.state.sessions.active_title(), "Essence odds");
}

#[test]
fn composer_send_streams_tokens_and_finishes() {
    let mut rt = runtime();
    send_prompt(&mut rt, "How do I cap resistances?");
    let id = rt.state.chat.streaming().expect("a streaming reply");
    assert!(
        wait_until(&mut rt, |rt| !message_text(rt, id).is_empty()),
        "a token arrived"
    );
    assert!(
        wait_until(&mut rt, |rt| rt.state.chat.streaming().is_none()),
        "the reply finished"
    );

    let reply = message_text(&rt, id);
    assert!(
        reply.contains("How do I cap resistances?"),
        "the demo reply echoes the prompt"
    );
    assert!(reply.chars().count() <= MAX_MESSAGE_CHARS);
    let user = rt
        .state
        .chat
        .messages
        .iter()
        .find(|message| message.role == MessageRole::User)
        .expect("the user message is in the transcript");
    assert_eq!(user.content, "How do I cap resistances?");
    assert!(
        rt.state.chat.composer.text.is_empty(),
        "sending clears the composer"
    );
}

#[test]
fn stop_cancels_the_reply_and_drops_stale_worker_tokens() {
    let mut rt = runtime();
    send_prompt(&mut rt, "Stop this reply");
    let id = rt.state.chat.streaming().expect("a streaming reply");
    let dropped_before = rt.state.bridge.stale_dropped();

    rt.click("stop-button");
    assert_eq!(rt.state.chat.streaming(), None, "Stop ends the stream");
    let frozen = message_text(&rt, id);
    assert!(wait_until(&mut rt, |rt| rt.state.bridge.stale_dropped()
        > dropped_before));
    assert_eq!(message_text(&rt, id), frozen, "cancelled tokens never land");
}

#[test]
fn fonts_and_icons_are_loaded() {
    assert_eq!(theme::FONTS.len(), 5);
    for font in theme::FONTS {
        assert!(!font.is_empty(), "a bundled font has bytes");
        assert!(font.len() > 1024, "a bundled font is more than a header");
        let magic = u32::from_be_bytes([font[0], font[1], font[2], font[3]]);
        let known = magic == 0x0001_0000 || magic == 0x7472_7565 || magic == 0x4f54_544f;
        assert!(known, "unknown font magic {magic:#x}");
    }
    assert_eq!(icons::ALL.len(), 45, "the icon catalog holds every icon");
    let mut names = std::collections::HashSet::new();
    for icon in icons::ALL {
        assert!(!icon.name.is_empty(), "every icon is named");
        assert!(names.insert(icon.name), "icon name {} is unique", icon.name);
        assert_eq!(icon.view, 24.0, "{} uses the 24 unit viewBox", icon.name);
        assert!(!icon.body.is_empty(), "{} carries markup", icon.name);
    }
}

#[test]
fn new_chat_on_the_empty_scene_starts_a_session() {
    let mut rt = runtime();
    rt.update(|s, _| scene_empty(s));
    rt.frame(DT);
    assert_eq!(rt.state.sessions.active_session, None);

    rt.click("new-chat");
    rt.frame(DT);
    assert_eq!(rt.state.sessions.active_session, Some(1));
    assert!(rt.find("session-1").is_some(), "the new chat is listed");
}

#[test]
#[should_panic(expected = "session ids start at one")]
fn zero_id_session_summary_is_rejected() {
    let _ = SessionSummary::new(0, "Invalid", "");
}

#[test]
#[should_panic(expected = "a comparison needs a slot")]
fn empty_slot_comparison_is_rejected() {
    let _ = ComparisonSummary::new(ComparisonVerdict::Inspect, "", "Onyx", "same");
}

#[test]
#[should_panic(expected = "a dps delta must be finite")]
fn non_finite_dps_percent_is_rejected() {
    let card = ComparisonSummary::new(ComparisonVerdict::Inspect, "Ring", "Onyx", "same");
    let _ = card.with_dps_percent(f32::NAN);
}
