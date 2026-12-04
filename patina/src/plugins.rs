//! Plugin / hook system.
//!
//! A plugin can: contribute commands (shown in the palette), bind keys to
//! commands, filter network requests (ad blocking), and inject scripts after
//! page load. Plugins never touch the UI directly; they return `Action`s that
//! the app executes, which keeps them safe and testable.
use crate::engine::RequestFilter;
use std::collections::HashSet;
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, RwLock};

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    NewTab(String), Navigate(String), CloseTab, Reload, Back, Forward, NextTab,
    FocusOmnibox, TogglePalette, ToggleSettings, RunJs(String), Toast(String),
}

#[derive(Clone, Debug)]
pub struct Command { pub id: String, pub title: String }
impl Command { fn new(id: &str, title: &str) -> Self { Self { id: id.into(), title: title.into() } } }

/// `command` = Ctrl on Windows/Linux, Cmd on macOS (egui's `Modifiers::command`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyCombo { pub command: bool, pub shift: bool, pub key: String }
impl KeyCombo { pub fn new(command: bool, shift: bool, key: &str) -> Self { Self { command, shift, key: key.into() } } }

pub struct PluginCtx { pub active_url: Option<String> }

pub trait Plugin: Send {
    fn name(&self) -> &str;
    fn commands(&self) -> Vec<Command> { vec![] }
    fn keybindings(&self) -> Vec<(KeyCombo, String)> { vec![] }
    /// Return Some(actions) if this plugin handled the command.
    fn run_command(&mut self, _id: &str, _ctx: &PluginCtx) -> Option<Vec<Action>> { None }
    fn request_filter(&self) -> Option<RequestFilter> { None }
    /// Scripts to run in the page after load (automation / user-scripts).
    fn on_page_load(&mut self, _url: &str) -> Vec<String> { vec![] }
    /// JS injected at document start in every page.
    fn init_script(&self) -> Option<String> { None }
}

pub struct PluginHost { plugins: Vec<Box<dyn Plugin>> }

impl PluginHost {
    pub fn with_defaults() -> Self {
        Self { plugins: vec![Box::new(BuiltinPlugin), Box::new(AdBlockPlugin::new()), Box::new(PageToolsPlugin)] }
    }
    pub fn register(&mut self, p: Box<dyn Plugin>) { self.plugins.push(p); }
    pub fn plugin_names(&self) -> Vec<String> { self.plugins.iter().map(|p| p.name().to_string()).collect() }

    pub fn all_commands(&self) -> Vec<Command> { self.plugins.iter().flat_map(|p| p.commands()).collect() }

    pub fn command_for_key(&self, combo: &KeyCombo) -> Option<String> {
        // Later-registered plugins win, so users can override built-ins.
        self.plugins.iter().rev().flat_map(|p| p.keybindings()).find(|(k, _)| k == combo).map(|(_, c)| c)
    }

    pub fn run_command(&mut self, id: &str, ctx: &PluginCtx) -> Vec<Action> {
        for p in self.plugins.iter_mut() {
            if let Some(a) = p.run_command(id, ctx) { return a; }
        }
        vec![Action::Toast(format!("Unknown command: {id}"))]
    }

    /// Combined filter: a request is allowed only if EVERY plugin allows it.
    pub fn request_filter(&self) -> RequestFilter {
        let filters: Vec<RequestFilter> = self.plugins.iter().filter_map(|p| p.request_filter()).collect();
        Arc::new(move |url| filters.iter().all(|f| f(url)))
    }

    pub fn init_script(&self) -> String {
        self.plugins.iter().filter_map(|p| p.init_script()).collect::<Vec<_>>().join("\n")
    }

    pub fn page_load_scripts(&mut self, url: &str) -> Vec<String> {
        self.plugins.iter_mut().flat_map(|p| p.on_page_load(url)).collect()
    }
}

// ---------------------------------------------------------------- built-ins

pub struct BuiltinPlugin;
impl Plugin for BuiltinPlugin {
    fn name(&self) -> &str { "builtin" }
    fn commands(&self) -> Vec<Command> {
        vec![
            Command::new("tab.new", "New tab"), Command::new("tab.close", "Close tab"),
            Command::new("tab.next", "Next tab"), Command::new("nav.back", "Back"),
            Command::new("nav.forward", "Forward"), Command::new("page.reload", "Reload page"),
            Command::new("omnibox.focus", "Focus address bar"),
            Command::new("palette.toggle", "Command palette"), Command::new("settings.toggle", "Settings"),
        ]
    }
    fn keybindings(&self) -> Vec<(KeyCombo, String)> {
        // Edit or add bindings here (or write a plugin that overrides them).
        [("t", "tab.new"), ("w", "tab.close"), ("e", "tab.next"), ("r", "page.reload"),
         ("l", "omnibox.focus"), ("k", "palette.toggle"), (",", "settings.toggle")]
            .iter().map(|(k, c)| (KeyCombo::new(true, false, k), c.to_string())).collect()
    }
    fn run_command(&mut self, id: &str, _: &PluginCtx) -> Option<Vec<Action>> {
        Some(vec![match id {
            "tab.new" => Action::NewTab("about:blank".into()),
            "tab.close" => Action::CloseTab, "tab.next" => Action::NextTab,
            "nav.back" => Action::Back, "nav.forward" => Action::Forward,
            "page.reload" => Action::Reload, "omnibox.focus" => Action::FocusOmnibox,
            "palette.toggle" => Action::TogglePalette, "settings.toggle" => Action::ToggleSettings,
            _ => return None,
        }])
    }
}

/// Host-suffix blocklist. Toggle with the "adblock.toggle" command.
pub struct AdBlockPlugin { enabled: Arc<AtomicBool>, hosts: Arc<RwLock<HashSet<String>>> }
impl AdBlockPlugin {
    pub fn new() -> Self {
        let hosts = ["doubleclick.net", "googlesyndication.com", "adservice.google.com",
                     "ads.twitter.com", "taboola.com", "outbrain.com"]
            .iter().map(|s| s.to_string()).collect();
        Self { enabled: Arc::new(AtomicBool::new(true)), hosts: Arc::new(RwLock::new(hosts)) }
    }
}
impl Plugin for AdBlockPlugin {
    fn name(&self) -> &str { "adblock" }
    fn commands(&self) -> Vec<Command> { vec![Command::new("adblock.toggle", "Toggle ad blocking")] }
    fn run_command(&mut self, id: &str, _: &PluginCtx) -> Option<Vec<Action>> {
        if id != "adblock.toggle" { return None; }
        let now = !self.enabled.load(Ordering::Relaxed);
        self.enabled.store(now, Ordering::Relaxed);
        Some(vec![
            Action::RunJs(format!("window.__rb_adblock={now};")), // current page
            Action::Toast(format!("Ad blocking {}", if now { "on" } else { "off" })),
        ])
    }
    /// Best-effort sub-resource blocking for engines without request interception.
    fn init_script(&self) -> Option<String> {
        let hosts: Vec<String> = self.hosts.read().unwrap().iter().map(|h| format!("{h:?}")).collect();
        Some(format!(r#"(function(){{const H=[{}];
const blocked=u=>{{try{{if(window.__rb_adblock===false)return false;const h=new URL(u,location.href).hostname;return H.some(d=>h===d||h.endsWith('.'+d));}}catch(e){{return false}}}};
const of=window.fetch;window.fetch=function(i,o){{const u=typeof i==='string'?i:(i&&i.url);if(blocked(u))return Promise.reject(new TypeError('blocked'));return of.apply(this,arguments)}};
const oo=XMLHttpRequest.prototype.open;XMLHttpRequest.prototype.open=function(m,u){{if(blocked(u))this.__b=1;return oo.apply(this,arguments)}};
const os=XMLHttpRequest.prototype.send;XMLHttpRequest.prototype.send=function(){{if(this.__b)return;return os.apply(this,arguments)}};
const rm=n=>{{if(n.nodeType===1&&['SCRIPT','IMG','IFRAME'].includes(n.tagName)&&n.src&&blocked(n.src))n.remove()}};
new MutationObserver(ms=>ms.forEach(m=>m.addedNodes.forEach(rm))).observe(document,{{childList:true,subtree:true}});}})();"#,
            hosts.join(",")))
    }
    fn request_filter(&self) -> Option<RequestFilter> {
        let (en, hosts) = (self.enabled.clone(), self.hosts.clone());
        Some(Arc::new(move |u| {
            if !en.load(Ordering::Relaxed) { return true; }
            let Some(host) = url::Url::parse(u).ok().and_then(|u| u.host_str().map(String::from)) else { return true };
            let h = hosts.read().unwrap();
            !h.iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
        }))
    }
}

/// Example of page/script automation.
pub struct PageToolsPlugin;
impl Plugin for PageToolsPlugin {
    fn name(&self) -> &str { "page-tools" }
    fn commands(&self) -> Vec<Command> {
        vec![Command::new("page.force-dark", "Force dark mode on page"),
             Command::new("page.copy-url", "Show current URL")]
    }
    fn run_command(&mut self, id: &str, ctx: &PluginCtx) -> Option<Vec<Action>> {
        match id {
            "page.force-dark" => Some(vec![Action::RunJs(
                "document.documentElement.style.filter='invert(1) hue-rotate(180deg)';".into())]),
            "page.copy-url" => Some(vec![Action::Toast(ctx.active_url.clone().unwrap_or_default())]),
            _ => None,
        }
    }
}
