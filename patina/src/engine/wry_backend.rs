//! Patina's real rendering via `wry`: one native web view per tab, parented to the egui
//! window. macOS = WKWebView, Windows = WebView2 (Chromium), Linux = WebKitGTK
//! (child views only work reliably on X11).
//!
//! Notes / limits:
//! * Native views draw ABOVE egui. The app hides the active view while
//!   overlays (settings, command palette) are open.
//! * Views must be created on the main thread with the parent window, so
//!   `create_view` only queues; `pump()` (called every frame) builds them.
//! * Request blocking: top-level/frame navigations go through the Rust
//!   `RequestFilter`; sub-resources are covered best-effort by an injected JS
//!   script (see AdBlockPlugin::init_script). WKWebView has no general
//!   request-interception API; CEF/WebView2 would.
//! * Back/forward availability is approximate (history.length via IPC).
use super::*;
use crate::settings::{Bookmark, HistoryItem};
use std::{cell::{Cell, RefCell}, collections::HashMap, rc::Rc};
use wry::{
    dpi::{LogicalPosition, LogicalSize},
    PageLoadEvent, Rect, WebView, WebViewBuilder,
};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Build a safe, useful New Tab document. URL and text values are escaped before
/// insertion; links still use normal browser navigation.
fn search_engine_name(template: &str) -> String {
    let host = url::Url::parse(template).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_else(|| "your search engine".into());
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let label = match host {
        "duckduckgo.com" => "DuckDuckGo", "google.com" => "Google", "bing.com" => "Bing",
        "search.brave.com" => "Brave Search", "ecosia.org" => "Ecosia", "kagi.com" => "Kagi",
        _ => host.split('.').next().unwrap_or("your search engine"),
    };
    label.to_string()
}

fn new_tab_html(bookmarks: &[Bookmark], history: &[HistoryItem], search_template: &str) -> String {
    let mut tiles = String::new();
    if !bookmarks.is_empty() {
        tiles.push_str("<h2>Bookmarks</h2><div class=\"tiles\">");
        for b in bookmarks.iter().take(12) {
            let initial: String = b.title.chars().next().unwrap_or('?').to_uppercase().collect();
            tiles.push_str(&format!("<a class=\"tile\" href=\"{}\"><span class=\"ico\">{}</span><span class=\"lbl\">{}</span></a>", esc(&b.url), esc(&initial), esc(&b.title)));
        }
        tiles.push_str("</div>");
    }
    let mut recent = String::new();
    if !history.is_empty() {
        recent.push_str("<h2>Recently visited</h2><div class=\"recent\">");
        for h in history.iter().rev().take(6) {
            let host = url::Url::parse(&h.url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
            recent.push_str(&format!("<a href=\"{}\">{}<small>{}</small></a>", esc(&h.url), esc(&h.title), esc(&host)));
        }
        recent.push_str("</div>");
    }
    let engine = esc(&search_engine_name(search_template));
    format!(r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="color-scheme" content="dark light"><title>New Tab</title>
<style>
*{{box-sizing:border-box}}:root{{--bg:#f5f5f2;--fg:#22231f;--mut:#777970;--line:#dedfd8;--card:#fff;--accent:#557b68;--soft:#e9eee9}}@media(prefers-color-scheme:dark){{:root{{--bg:#171916;--fg:#eff0e9;--mut:#a1a59b;--line:#353931;--card:#22251f;--accent:#a2c8ad;--soft:#2b342c}}}}body{{margin:0;background:radial-gradient(ellipse at 50% 0%,color-mix(in srgb,var(--soft) 75%,transparent),transparent 55%),var(--bg);color:var(--fg);font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",system-ui,sans-serif;min-height:100vh}}main{{width:min(760px,90vw);margin:0 auto;padding:clamp(72px,16vh,160px) 0 48px}}header{{text-align:center;margin-bottom:34px}}h1{{font-size:clamp(42px,7vw,62px);line-height:1;letter-spacing:-.075em;font-weight:650;margin:0;color:var(--fg)}}p.sub{{margin:13px 0 0;color:var(--mut);font-size:15px}}form{{height:60px;display:flex;align-items:center;gap:13px;padding:0 19px;border:1px solid var(--line);border-radius:18px;background:var(--card);box-shadow:0 10px 35px rgba(0,0,0,.07);transition:border-color .18s,box-shadow .18s}}form:focus-within{{border-color:var(--accent);box-shadow:0 0 0 4px color-mix(in srgb,var(--accent) 15%,transparent),0 10px 35px rgba(0,0,0,.07)}}form svg{{width:20px;height:20px;flex:none;color:var(--mut)}}#q{{width:100%;border:0;outline:0;background:transparent;color:var(--fg);font:inherit;font-size:16px}}#q::placeholder{{color:var(--mut)}}h2{{font-size:11px;text-transform:uppercase;letter-spacing:.12em;color:var(--mut);margin:42px 0 14px}}.tiles{{display:grid;grid-template-columns:repeat(auto-fill,minmax(112px,1fr));gap:12px}}.tile{{display:flex;flex-direction:column;align-items:center;gap:11px;padding:19px 10px;background:var(--card);border:1px solid var(--line);border-radius:16px;text-decoration:none;color:var(--fg);font-size:13px;transition:transform .15s,border-color .15s}}.tile:hover{{transform:translateY(-2px);border-color:var(--accent)}}.ico{{width:42px;height:42px;border-radius:14px;background:var(--soft);color:var(--accent);display:grid;place-items:center;font-weight:700;font-size:18px}}.lbl{{max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}.recent a{{display:flex;align-items:center;justify-content:space-between;gap:16px;padding:12px 14px;border-radius:10px;color:var(--fg);text-decoration:none;font-size:14px}}.recent a:hover{{background:var(--soft)}}.recent small{{color:var(--mut);flex:none}}@media(max-width:520px){{.recent small{{display:none}}}}
</style></head><body><main><header><h1>patina</h1><p class="sub">A little space for the web.</p></header><form id="f"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="10.8" cy="10.8" r="6.8"/><path d="m16 16 4.2 4.2"/></svg><input id="q" autocomplete="off" autofocus placeholder="Search {engine} or enter address" aria-label="Search {engine} or enter address"></form>{tiles}{recent}</main>
<script>document.getElementById('f').addEventListener('submit',function(e){{e.preventDefault();var v=document.getElementById('q').value.trim();if(v&&window.ipc)window.ipc.postMessage('go:'+v)}});setTimeout(function(){{document.getElementById('q').focus()}},50);</script></body></html>"#)
}

// Posts history length so the shell can enable the Back button.
// Also forwards Cmd/Ctrl shortcuts to the shell, because a focused native web view
// swallows keyboard events before egui sees them.
const HISTORY_SCRIPT: &str = r#"window.addEventListener('load',()=>{try{window.ipc.postMessage('h:'+history.length)}catch(e){}});
window.addEventListener('keydown',e=>{if(!(e.metaKey||e.ctrlKey))return;const k=e.key.toLowerCase();
if(['t','w','e','r','l','k',','].includes(k)){e.preventDefault();e.stopPropagation();window.ipc.postMessage('k:'+(e.shiftKey?1:0)+':'+k)}},true);"#;

type Events = Rc<RefCell<Vec<EngineEvent>>>;

struct Pending { id: TabId, url: String, opts: ViewOptions, html: String }
struct View { wv: WebView, can_forward: Rc<Cell<bool>> }

pub struct WryEngine {
    events: Events,
    views: HashMap<TabId, View>,
    pending: Vec<Pending>,
    filter: Option<RequestFilter>,
    init_script: String,
    bounds: HashMap<TabId, (f32, f32, f32, f32)>,
    visible: HashMap<TabId, bool>,
    bookmarks: Vec<Bookmark>,
    history: Vec<HistoryItem>,
    search_template: String,
}

fn rect((x, y, w, h): (f32, f32, f32, f32)) -> Rect {
    Rect {
        position: LogicalPosition::new(x as f64, y as f64).into(),
        size: LogicalSize::new(w.max(0.0) as f64, h.max(0.0) as f64).into(),
    }
}

impl WryEngine {
    pub fn new() -> Self {
        Self { events: Rc::default(), views: HashMap::new(), pending: vec![], filter: None,
               init_script: String::new(), bounds: HashMap::new(), visible: HashMap::new(), bookmarks: vec![], history: vec![], search_template: "https://duckduckgo.com/?q={}".into() }
    }

    fn build(&self, parent: &eframe::Frame, p: &Pending) -> Result<View, wry::Error> {
        let id = p.id;
        let can_forward = Rc::new(Cell::new(false));
        let (ev_nav, ev_load, ev_title, ev_ipc) =
            (self.events.clone(), self.events.clone(), self.events.clone(), self.events.clone());
        let filter = self.filter.clone();
        let cf = can_forward.clone();
        let init = format!("{}\n{}", self.init_script, HISTORY_SCRIPT);
        let bounds = self.bounds.get(&id).copied().unwrap_or((0.0, 0.0, 1.0, 1.0));

        let mut b = WebViewBuilder::new()
            .with_bounds(rect(bounds))
            .with_visible(self.visible.get(&id).copied().unwrap_or(true))
            .with_initialization_script(&init)
            .with_navigation_handler(move |url: String| {
                let allow = filter.as_ref().map_or(true, |f| f(&url));
                if !allow { ev_nav.borrow_mut().push(EngineEvent::Blocked(id, url)); }
                allow
            })
            .with_on_page_load_handler(move |evt, url| {
                let internal = url.starts_with("about:") || url.starts_with("data:") || url.starts_with("blob:");
                let mut e = ev_load.borrow_mut();
                if !internal { e.push(EngineEvent::Url(id, url)); }
                e.push(EngineEvent::Loading(id, matches!(evt, PageLoadEvent::Started)));
            })
            .with_document_title_changed_handler(move |t| {
                if !t.is_empty() { ev_title.borrow_mut().push(EngineEvent::Title(id, t)); }
            })
            .with_ipc_handler(move |req: wry::http::Request<String>| {
                let body = req.body();
                if let Some(n) = body.strip_prefix("h:").and_then(|n| n.parse::<u32>().ok()) {
                    ev_ipc.borrow_mut().push(EngineEvent::NavState { id, can_back: n > 1, can_forward: cf.get() });
                } else if let Some(value) = body.strip_prefix("go:") {
                    ev_ipc.borrow_mut().push(EngineEvent::NavigateText(id, value.to_string()));
                } else if let Some(rest) = body.strip_prefix("k:") {
                    let mut it = rest.splitn(2, ':');
                    let shift = it.next() == Some("1");
                    if let Some(k) = it.next() {
                        ev_ipc.borrow_mut().push(EngineEvent::Key { shift, key: k.to_string() });
                    }
                }
            });
        if let Some(ua) = &p.opts.user_agent { b = b.with_user_agent(ua); }
        b = if p.url == "about:blank" { b.with_html(&p.html) } else { b.with_url(&p.url) };
        Ok(View { wv: b.build_as_child(parent)?, can_forward })
    }
}

impl Engine for WryEngine {
    fn name(&self) -> &'static str { "wry (WKWebView / WebView2)" }
    fn renders_natively(&self) -> bool { true }
    fn set_request_filter(&mut self, f: RequestFilter) { self.filter = Some(f); }
    fn set_init_script(&mut self, s: String) { self.init_script = s; }
    fn set_new_tab_data(&mut self, bookmarks: Vec<Bookmark>, history: Vec<HistoryItem>, search_template: String) { self.bookmarks = bookmarks; self.history = history; self.search_template = search_template; }

    fn create_view(&mut self, id: TabId, url: &str, opts: &ViewOptions) {
        self.visible.insert(id, true);
        self.pending.push(Pending { id, url: url.into(), opts: opts.clone(), html: new_tab_html(&self.bookmarks, &self.history, &self.search_template) });
    }

    fn pump(&mut self, parent: &eframe::Frame) {
        for p in std::mem::take(&mut self.pending) {
            match self.build(parent, &p) {
                Ok(v) => { self.views.insert(p.id, v); }
                Err(e) => self.events.borrow_mut().push(EngineEvent::Title(p.id, format!("view error: {e}"))),
            }
        }
    }

    fn destroy_view(&mut self, id: TabId) {
        self.views.remove(&id); // dropping the WebView tears down its process
        self.pending.retain(|p| p.id != id);
        self.bounds.remove(&id);
        self.visible.remove(&id);
    }

    fn navigate(&mut self, id: TabId, url: &str) {
        if let Some(f) = &self.filter {
            if !f(url) { self.events.borrow_mut().push(EngineEvent::Blocked(id, url.into())); return; }
        }
        if let Some(p) = self.pending.iter_mut().find(|p| p.id == id) { p.url = url.into(); return; }
        if let Some(v) = self.views.get(&id) { v.can_forward.set(false); let _ = v.wv.load_url(url); }
    }
    fn back(&mut self, id: TabId) {
        if let Some(v) = self.views.get(&id) {
            v.can_forward.set(true);
            let _ = v.wv.evaluate_script("history.back()");
        }
    }
    fn forward(&mut self, id: TabId) { if let Some(v) = self.views.get(&id) { let _ = v.wv.evaluate_script("history.forward()"); } }
    fn reload(&mut self, id: TabId) { if let Some(v) = self.views.get(&id) { let _ = v.wv.evaluate_script("location.reload()"); } }

    fn set_visible(&mut self, id: TabId, vis: bool) {
        if self.visible.get(&id) == Some(&vis) { return; }
        self.visible.insert(id, vis);
        if let Some(v) = self.views.get(&id) { let _ = v.wv.set_visible(vis); }
    }
    /// The OS web view already throttles hidden views; nothing extra to do here.
    fn set_throttled(&mut self, _: TabId, _: bool) {}
    fn run_js(&mut self, id: TabId, s: &str) { if let Some(v) = self.views.get(&id) { let _ = v.wv.evaluate_script(s); } }

    fn set_bounds(&mut self, id: TabId, x: f32, y: f32, w: f32, h: f32) {
        let b = (x, y, w, h);
        if self.bounds.get(&id) == Some(&b) { return; }
        self.bounds.insert(id, b);
        if let Some(v) = self.views.get(&id) { let _ = v.wv.set_bounds(rect(b)); }
    }
    fn frame(&self, _: TabId) -> Option<&Frame> { None }
    fn poll(&mut self) -> Vec<EngineEvent> { std::mem::take(&mut *self.events.borrow_mut()) }
}
