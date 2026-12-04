//! Engine abstraction. The UI shell only talks to this trait, so the browser
//! engine (CEF today, WebView2/WebKit later) is swappable.
use crate::tabs::TabId;
use std::sync::Arc;

pub mod cef_backend;
pub mod null;
pub mod wry_backend;

/// Return `true` to ALLOW the request, `false` to block it.
/// Must be thread-safe: CEF calls it from its IO thread.
pub type RequestFilter = Arc<dyn Fn(&str) -> bool + Send + Sync>;

#[derive(Clone, Debug, Default)]
pub struct ViewOptions {
    pub user_agent: Option<String>,
}

/// CPU-side frame from off-screen rendering (BGRA8), uploaded as an egui texture.
pub struct Frame { pub width: usize, pub height: usize, pub bgra: Vec<u8> }

#[derive(Debug)]
pub enum EngineEvent {
    Url(TabId, String),
    Title(TabId, String),
    Loading(TabId, bool),
    NavState { id: TabId, can_back: bool, can_forward: bool },
    Blocked(TabId, String),
    NavigateText(TabId, String),
    /// Shortcut pressed while the page had keyboard focus (page eats keys otherwise).
    Key { shift: bool, key: String },
}

pub trait Engine {
    fn set_request_filter(&mut self, f: RequestFilter);
    fn create_view(&mut self, id: TabId, url: &str, opts: &ViewOptions);
    /// Destroy the view and free its renderer (used for suspension and close).
    fn destroy_view(&mut self, id: TabId);
    fn navigate(&mut self, id: TabId, url: &str);
    fn back(&mut self, id: TabId);
    fn forward(&mut self, id: TabId);
    fn reload(&mut self, id: TabId);
    fn set_visible(&mut self, id: TabId, visible: bool);
    /// Background throttling: lower frame rate / timers for hidden views.
    fn set_throttled(&mut self, id: TabId, throttled: bool);
    fn run_js(&mut self, id: TabId, script: &str);
    /// Logical-pixel rectangle (relative to the window) the page should occupy.
    fn set_bounds(&mut self, id: TabId, x: f32, y: f32, w: f32, h: f32);
    /// Create queued views; needs the parent window, so it runs once per frame.
    fn pump(&mut self, _parent: &eframe::Frame) {}
    /// Script injected at document start in every page (e.g. ad-block shim).
    fn set_init_script(&mut self, _s: String) {}
    fn set_new_tab_data(&mut self, _bookmarks: Vec<crate::settings::Bookmark>, _history: Vec<crate::settings::HistoryItem>, _search_template: String) {}
    /// True if the engine draws pages itself (native child views).
    fn renders_natively(&self) -> bool { false }
    fn frame(&self, id: TabId) -> Option<&Frame>;
    /// Drain pending events. Call once per UI frame.
    fn poll(&mut self) -> Vec<EngineEvent>;
    fn name(&self) -> &'static str;
}

/// Pick the backend. `NullEngine` = no rendering (useful for UI work);
/// swap in a CEF engine once cef_backend.rs is implemented.
pub fn create_engine() -> Box<dyn Engine> {
    Box::new(wry_backend::WryEngine::new())
}
