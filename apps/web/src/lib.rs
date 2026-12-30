//! Play many YouTube videos at once and mix them together.

// Views are deeply nested types, and optimized builds run into the default limit.
#![recursion_limit = "256"]

pub mod api;
pub mod app;
pub mod client;
pub mod components;
pub mod model;
#[cfg(feature = "ssr")]
pub mod server;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(app::App);
}
