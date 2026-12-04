//! Persisted settings. Stored as JSON in the OS config dir.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Bookmark { pub title: String, pub url: String }
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct HistoryItem { pub title: String, pub url: String }

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme { Dark, Light }

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Startup { NewTab, Homepage, RestoreSession }

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Permission { Ask, Allow, Block }

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermKind { Camera, Microphone, Location, Notifications }

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SitePerms {
    pub camera: Permission,
    pub microphone: Permission,
    pub location: Permission,
    pub notifications: Permission,
}
impl Default for SitePerms {
    fn default() -> Self {
        Self { camera: Permission::Ask, microphone: Permission::Ask,
               location: Permission::Ask, notifications: Permission::Block }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PerfSettings {
    /// Suspend (destroy renderer for) inactive tabs after N seconds. 0 = never.
    pub suspend_after_secs: u64,
    /// Lower frame rate / timers for hidden tabs that are not suspended yet.
    pub throttle_background: bool,
    /// On-disk HTTP cache limit.
    pub cache_size_mb: u32,
    /// Upper bound on renderer processes (0 = Chromium default).
    pub max_renderer_processes: u32,
    /// V8 old-space heap cap per renderer (0 = default).
    pub js_heap_limit_mb: u32,
    /// Chromium "low end device mode": trades speed for RAM.
    pub low_memory_mode: bool,
}
impl Default for PerfSettings {
    fn default() -> Self {
        Self { suspend_after_secs: 300, throttle_background: true, cache_size_mb: 256,
               max_renderer_processes: 4, js_heap_limit_mb: 512, low_memory_mode: true }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Settings {
    pub theme: Theme,
    pub startup: Startup,
    pub homepage: String,
    /// `{}` is replaced with the percent-encoded query.
    pub search_template: String,
    pub custom_user_agent: Option<String>,
    pub site_permissions: BTreeMap<String, SitePerms>,
    pub perf: PerfSettings,
    pub last_session: Vec<String>,
    #[serde(default)] pub bookmarks: Vec<Bookmark>,
    #[serde(default)] pub history: Vec<HistoryItem>,
    #[serde(default)] pub compact_chrome: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            startup: Startup::NewTab,
            homepage: "https://example.com".into(),
            search_template: "https://duckduckgo.com/?q={}".into(),
            custom_user_agent: None,
            site_permissions: BTreeMap::new(),
            perf: PerfSettings::default(),
            last_session: vec![],
            bookmarks: vec![],
            history: vec![],
            compact_chrome: false,
        }
    }
}

impl Settings {
    fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("patina").join("settings.json"))
    }
    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) {
        if let Some(p) = Self::path() {
            let _ = std::fs::create_dir_all(p.parent().unwrap());
            if let Ok(s) = serde_json::to_string_pretty(self) {
                let _ = std::fs::write(p, s);
            }
        }
    }
    /// Used by the engine's permission handler.
    pub fn permission_for(&self, host: &str, kind: PermKind) -> Permission {
        let p = self.site_permissions.get(host).cloned().unwrap_or_default();
        match kind {
            PermKind::Camera => p.camera,
            PermKind::Microphone => p.microphone,
            PermKind::Location => p.location,
            PermKind::Notifications => p.notifications,
        }
    }
}
