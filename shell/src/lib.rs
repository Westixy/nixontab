//! nixontab UI components, in Leptos (CSR), mounted by the workbench page:
//! - [`Splash`]: the boot splash over the live, blurred boot log;
//! - [`AgentView`]: the agent chat (VS Code sidebar, or the Bureau's assistant panel);
//! - [`DeskView`]: the user interface ("Bureau"): spaces, modules, account.

mod agent;
mod i18n;
mod desk;
mod ansi;
mod splash;
mod machine;

pub use agent::AgentView;
pub use desk::DeskView;
pub use i18n::set_language;
pub use splash::Splash;

use wasm_bindgen::prelude::*;

/// Milliseconds since page load.
pub(crate) fn now_ms() -> f64 {
    web_sys::window()
        .and_then(|w| w.performance())
        .map(|p| p.now())
        .unwrap_or_default()
}

pub(crate) fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

#[wasm_bindgen(start)]
pub fn start() {
    // Panics show up in the devtools console instead of "unreachable".
    std::panic::set_hook(Box::new(|info| {
        web_sys_console_error(&info.to_string());
    }));
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn web_sys_console_error(s: &str);
}
