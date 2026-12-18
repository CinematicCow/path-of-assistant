//! Desktop entry point: the whole UI lives in the `poa_app` library.

#![forbid(unsafe_code)]

fn main() {
    poa_app::app().run();
}
