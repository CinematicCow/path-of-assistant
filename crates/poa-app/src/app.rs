//! App specification: window, fonts, scenes, setup and poll.

use rune::{App, AppSpec, Tx, Waker};

use crate::state::{AppState, scene_empty, scene_sample};
use crate::theme;
use crate::views;

/// Window title from the original Next.js metadata.
pub const TITLE: &str = "PoE 2 Assistant — Build & Mechanics Workspace";

/// The app specification shared by the desktop app and headless tests.
pub fn spec() -> AppSpec<AppState> {
    assert!(!TITLE.is_empty(), "the window has a title");
    assert!(
        theme::WINDOW.0 > 0.0 && theme::WINDOW.1 > 0.0,
        "the window has a positive size"
    );
    debug_assert!(!theme::FONTS.is_empty(), "the app ships its fonts");
    AppSpec {
        min_size: Some(theme::MIN_WINDOW),
        fonts: theme::FONTS,
        families: theme::FAMILIES,
        scenes: &[("empty", scene_empty), ("sample", scene_sample)],
        setup: Some(setup),
        poll: Some(poll),
        ..AppSpec::new(TITLE, theme::WINDOW, AppState::default, views::root)
    }
}

fn setup(state: &mut AppState, waker: Waker) {
    state.bridge.set_waker(waker);
}

fn poll(state: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    debug_assert!(now.is_finite(), "the frame clock is a real time");
    let changed = state.poll_bridge();
    if changed {
        tx.instant();
    }
    changed
}

/// The desktop app, with the bridge wired to the app handle.
pub fn app() -> App<AppState> {
    let app = App::new(spec());
    let handle = app.handle();
    app.init(move || AppState::with_handle(handle))
}
