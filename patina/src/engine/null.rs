//! Placeholder engine: no web rendering, but implements navigation history,
//! request filtering and events so the entire shell (tabs, suspension, plugins,
//! settings) is exercisable without CEF.
use super::*;
use std::collections::HashMap;

struct View { history: Vec<String>, idx: usize, visible: bool, throttled: bool, js_log: Vec<String> }

pub struct NullEngine {
    views: HashMap<TabId, View>,
    events: Vec<EngineEvent>,
    filter: Option<RequestFilter>,
}

impl NullEngine {
    pub fn new() -> Self { Self { views: HashMap::new(), events: vec![], filter: None } }

    fn emit_nav(&mut self, id: TabId) {
        if let Some(v) = self.views.get(&id) {
            let url = v.history[v.idx].clone();
            let title = url::Url::parse(&url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or(url.clone());
            self.events.push(EngineEvent::Url(id, url));
            self.events.push(EngineEvent::Title(id, title));
            self.events.push(EngineEvent::NavState { id, can_back: v.idx > 0, can_forward: v.idx + 1 < v.history.len() });
            self.events.push(EngineEvent::Loading(id, false));
        }
    }
}

impl Engine for NullEngine {
    fn name(&self) -> &'static str { "null (no rendering)" }
    fn set_request_filter(&mut self, f: RequestFilter) { self.filter = Some(f); }

    fn create_view(&mut self, id: TabId, url: &str, _o: &ViewOptions) {
        self.views.insert(id, View { history: vec![], idx: 0, visible: true, throttled: false, js_log: vec![] });
        self.navigate(id, url);
    }
    fn destroy_view(&mut self, id: TabId) { self.views.remove(&id); }

    fn navigate(&mut self, id: TabId, url: &str) {
        if let Some(f) = &self.filter {
            if !f(url) { self.events.push(EngineEvent::Blocked(id, url.to_string())); return; }
        }
        if let Some(v) = self.views.get_mut(&id) {
            v.history.truncate(v.idx + if v.history.is_empty() { 0 } else { 1 });
            v.history.push(url.to_string());
            v.idx = v.history.len() - 1;
        }
        self.emit_nav(id);
    }
    fn back(&mut self, id: TabId) {
        if let Some(v) = self.views.get_mut(&id) { if v.idx > 0 { v.idx -= 1; } }
        self.emit_nav(id);
    }
    fn forward(&mut self, id: TabId) {
        if let Some(v) = self.views.get_mut(&id) { if v.idx + 1 < v.history.len() { v.idx += 1; } }
        self.emit_nav(id);
    }
    fn reload(&mut self, id: TabId) { self.emit_nav(id); }
    fn set_visible(&mut self, id: TabId, vis: bool) { if let Some(v) = self.views.get_mut(&id) { v.visible = vis; } }
    fn set_throttled(&mut self, id: TabId, t: bool) { if let Some(v) = self.views.get_mut(&id) { v.throttled = t; } }
    fn run_js(&mut self, id: TabId, s: &str) { if let Some(v) = self.views.get_mut(&id) { v.js_log.push(s.to_string()); } }
    fn set_bounds(&mut self, _: TabId, _: f32, _: f32, _: f32, _: f32) {}
    fn frame(&self, _: TabId) -> Option<&Frame> { None }
    fn poll(&mut self) -> Vec<EngineEvent> { std::mem::take(&mut self.events) }
}
