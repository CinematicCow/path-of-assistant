//! Bounded worker bridge for backend calls: request generations fence stale replies,
//! deliveries never block the UI thread, and every queue has a hard cap.

use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::time::Duration;

use rune::{AppHandle, Latest, Waker, task};

use crate::state::{AppState, EnvGroup, MAX_TOKEN_CHARS, clamp_text, worker_env_groups};

/// Hard cap on events waiting for the UI thread.
pub const MAX_QUEUED_EVENTS: usize = 64;
/// Events the UI applies per frame, so one burst never stalls a frame.
pub const MAX_DRAIN_PER_FRAME: usize = 16;
/// Tokens one demo reply can stream.
pub const MAX_REPLY_TOKENS: usize = 120;
/// Longest prompt echoed by the demo reply.
pub const MAX_ECHO_CHARS: usize = 80;
/// Pause between demo tokens; the reply visibly streams.
pub const TOKEN_DELAY: Duration = Duration::from_millis(6);

/// One event produced off the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BridgeEvent {
    Token {
        generation: u64,
        message_id: u64,
        token: String,
    },
    Done {
        generation: u64,
        message_id: u64,
    },
}

/// One event the UI applies after the generation fence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiEvent {
    Token { message_id: u64, token: String },
    ReplyDone { message_id: u64 },
    Sessions(Vec<EnvGroup>),
}

/// Applies the generation fence to one worker event.
fn fenced(generation: u64, event: BridgeEvent) -> Result<UiEvent, ()> {
    match event {
        BridgeEvent::Token {
            generation: event_generation,
            message_id,
            token,
        } => {
            if event_generation != generation {
                return Err(());
            }
            Ok(UiEvent::Token { message_id, token })
        }
        BridgeEvent::Done {
            generation: event_generation,
            message_id,
        } => {
            if event_generation != generation {
                return Err(());
            }
            Ok(UiEvent::ReplyDone { message_id })
        }
    }
}

/// Fences and applies one worker event on the UI thread; true when the view changed.
pub(crate) fn apply_fenced(state: &mut AppState, event: BridgeEvent) -> bool {
    match fenced(state.bridge.generation, event) {
        Ok(event) => state.apply_ui_event(event),
        Err(()) => {
            state.bridge.stale_dropped = state.bridge.stale_dropped.saturating_add(1);
            false
        }
    }
}

/// Cloneable delivery end handed to workers.
#[derive(Clone)]
pub struct BridgeSender {
    tx: SyncSender<BridgeEvent>,
    handle: Option<AppHandle<AppState>>,
}

impl BridgeSender {
    /// Delivers without blocking the UI thread or the worker.
    ///
    /// With an `AppHandle` the event applies through `update_if`; otherwise it queues on the
    /// bounded channel and [`Bridge::drain`] applies it. A full or closed queue drops the
    /// event and stops the streaming worker, so memory stays bounded.
    pub fn deliver(&self, event: BridgeEvent) -> bool {
        if let Some(handle) = &self.handle {
            handle.update_if(move |state, tx| {
                let changed = apply_fenced(state, event);
                if changed {
                    tx.instant();
                }
                changed
            });
            return true;
        }
        match self.tx.try_send(event) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => false,
        }
    }
}

/// The UI-side owner of the worker channel and the session refresh query.
pub struct Bridge {
    sender: SyncSender<BridgeEvent>,
    receiver: Receiver<BridgeEvent>,
    handle: Option<AppHandle<AppState>>,
    sessions: Latest<Vec<EnvGroup>>,
    generation: u64,
    stale_dropped: u64,
    refresh_count: u32,
}

impl Default for Bridge {
    fn default() -> Self {
        let (sender, receiver) = sync_channel(MAX_QUEUED_EVENTS);
        Self {
            sender,
            receiver,
            handle: None,
            sessions: Latest::default(),
            generation: 1,
            stale_dropped: 0,
            refresh_count: 0,
        }
    }
}

impl Bridge {
    /// Attaches the app handle so workers deliver through `AppHandle::update_if`.
    pub fn attach(&mut self, handle: AppHandle<AppState>) {
        assert!(self.handle.is_none(), "the bridge handle is attached once");
        self.handle = Some(handle);
    }

    /// Routes the session refresh answer back into poll.
    pub fn set_waker(&mut self, waker: Waker) {
        self.sessions.set_waker(waker);
    }

    /// Starts a bounded, cancellable demo reply worker.
    pub fn start_reply(&mut self, prompt: &str, message_id: u64) -> Result<(), String> {
        assert!(message_id > 0, "message ids start at one");
        assert!(!prompt.is_empty(), "a reply needs a prompt");
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        let sender = self.sender();
        let tokens = reply_tokens(prompt);
        task::spawn("poa-reply", move || {
            for token in tokens {
                std::thread::sleep(TOKEN_DELAY);
                if !sender.deliver(BridgeEvent::Token {
                    generation,
                    message_id,
                    token,
                }) {
                    return;
                }
            }
            sender.deliver(BridgeEvent::Done {
                generation,
                message_id,
            });
        })
        .map_err(|error| format!("Could not start the reply worker: {error}"))
    }

    /// Fences every in-flight reply; later events from older workers are dropped.
    pub fn cancel_reply(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    /// Asks a worker for the session list; the answer lands through `poll`.
    pub fn request_sessions(&mut self) {
        self.refresh_count = self.refresh_count.saturating_add(1);
        self.sessions
            .request(self.refresh_count, |_| worker_env_groups());
    }

    /// Collects at most one frame budget of fenced events plus a finished refresh.
    pub fn drain(&mut self) -> Vec<UiEvent> {
        let mut events = Vec::with_capacity(MAX_DRAIN_PER_FRAME + 1);
        for _ in 0..MAX_DRAIN_PER_FRAME {
            let Ok(event) = self.receiver.try_recv() else {
                break;
            };
            match fenced(self.generation, event) {
                Ok(event) => events.push(event),
                Err(()) => self.stale_dropped = self.stale_dropped.saturating_add(1),
            }
        }
        if let Some(groups) = self.sessions.take() {
            events.push(UiEvent::Sessions(groups));
        }
        debug_assert!(events.len() <= MAX_DRAIN_PER_FRAME + 1);
        events
    }

    /// Replies dropped because a newer request or a cancel fenced them.
    pub fn stale_dropped(&self) -> u64 {
        self.stale_dropped
    }

    /// Generation of the newest reply request.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    fn sender(&self) -> BridgeSender {
        BridgeSender {
            tx: self.sender.clone(),
            handle: self.handle.clone(),
        }
    }
}

/// Deterministic demo reply split into bounded word tokens.
pub fn reply_tokens(prompt: &str) -> Vec<String> {
    assert!(!prompt.is_empty(), "a reply needs a prompt");
    let prompt = clamp_text(prompt, MAX_ECHO_CHARS);
    let reply = format!(
        "You asked about \"{prompt}\". This demo reply streams from a bounded worker. \
         The real agent bridge lands in a later task."
    );
    let mut tokens: Vec<String> = Vec::new();
    for word in reply.split_whitespace().take(MAX_REPLY_TOKENS) {
        let mut token = format!("{word} ");
        if let Some(last) = tokens.last() {
            debug_assert!(!last.is_empty());
        }
        token = clamp_text(&token, MAX_TOKEN_CHARS);
        tokens.push(token);
    }
    if let Some(last) = tokens.last_mut() {
        last.truncate(last.trim_end().len());
    }
    debug_assert!(tokens.len() <= MAX_REPLY_TOKENS);
    debug_assert!(
        tokens
            .iter()
            .all(|token| token.chars().count() <= MAX_TOKEN_CHARS)
    );
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ChatState, MAX_MESSAGE_CHARS, MessageRole};

    fn token(generation: u64) -> BridgeEvent {
        BridgeEvent::Token {
            generation,
            message_id: 1,
            token: "hello".to_owned(),
        }
    }

    #[test]
    fn stale_generation_is_dropped_before_it_reaches_the_chat() {
        let mut state = AppState::default();
        let id = state.chat.push_assistant();
        let event = BridgeEvent::Token {
            generation: 0,
            message_id: id,
            token: "old".to_owned(),
        };
        assert!(!apply_fenced(&mut state, event));
        assert_eq!(state.bridge.stale_dropped(), 1);
        let message = state
            .chat
            .messages
            .iter()
            .find(|m| m.id == id)
            .expect("message");
        assert!(message.content.is_empty());
    }

    #[test]
    fn current_generation_reaches_the_chat() {
        let mut state = AppState::default();
        let id = state.chat.push_assistant();
        let generation = state.bridge.generation();
        let event = BridgeEvent::Token {
            generation,
            message_id: id,
            token: "new ".to_owned(),
        };
        assert!(apply_fenced(&mut state, event));
        let message = state
            .chat
            .messages
            .iter()
            .find(|m| m.id == id)
            .expect("message");
        assert_eq!(message.content, "new ");
    }

    #[test]
    fn cancel_fences_the_running_reply() {
        let mut bridge = Bridge::default();
        let before = bridge.generation();
        bridge.cancel_reply();
        assert_ne!(bridge.generation(), before);
        bridge.cancel_reply();
        assert_ne!(bridge.generation(), before + 1);
    }

    #[test]
    fn drain_applies_at_most_one_frame_budget() {
        let mut bridge = Bridge::default();
        let generation = bridge.generation();
        for _ in 0..MAX_QUEUED_EVENTS {
            bridge
                .sender
                .try_send(token(generation))
                .expect("queue has room");
        }
        assert_eq!(bridge.drain().len(), MAX_DRAIN_PER_FRAME);
        let rest = bridge.drain();
        assert_eq!(rest.len(), MAX_DRAIN_PER_FRAME);
    }

    #[test]
    fn the_queue_rejects_events_past_its_capacity() {
        let bridge = Bridge::default();
        let generation = bridge.generation();
        for _ in 0..MAX_QUEUED_EVENTS {
            bridge
                .sender
                .try_send(token(generation))
                .expect("queue has room");
        }
        let overflow = bridge.sender.try_send(token(generation));
        assert!(matches!(overflow, Err(TrySendError::Full(_))));
    }

    #[test]
    fn drain_is_empty_at_rest() {
        let mut bridge = Bridge::default();
        assert!(bridge.drain().is_empty());
    }

    #[test]
    fn reply_tokens_are_bounded_for_a_huge_prompt() {
        let prompt = "ş".repeat(10_000);
        let tokens = reply_tokens(&prompt);
        assert!(!tokens.is_empty());
        assert!(tokens.len() <= MAX_REPLY_TOKENS);
        assert!(
            tokens
                .iter()
                .all(|token| token.chars().count() <= MAX_TOKEN_CHARS)
        );
    }

    #[test]
    #[should_panic(expected = "needs a prompt")]
    fn reply_tokens_rejects_an_empty_prompt() {
        let _ = reply_tokens("");
    }

    #[test]
    fn a_finished_reply_stops_the_streaming_flag() {
        let mut chat = ChatState::default();
        let id = chat.push_assistant();
        assert_eq!(chat.streaming(), Some(id));
        assert!(chat.finish(id));
        assert!(!chat.finish(id));
        assert_eq!(chat.streaming(), None);
        let message = chat.messages.iter().find(|m| m.id == id).expect("message");
        assert_eq!(message.role, MessageRole::Assistant);
        assert!(message.content.chars().count() <= MAX_MESSAGE_CHARS);
    }
}
