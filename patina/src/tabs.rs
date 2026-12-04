//! Tab model. Suspension = the engine view is destroyed (freeing the renderer
//! process) while the tab keeps its URL/title so it can be reloaded on demand.
use std::time::{Duration, Instant};

pub type TabId = u64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabState { Live, Suspended }

pub struct Tab {
    pub id: TabId,
    pub title: String,
    pub url: String,
    pub state: TabState,
    pub pinned: bool,
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub last_active: Instant,
}

pub struct TabManager {
    pub tabs: Vec<Tab>,
    pub active: usize,
    next_id: TabId,
}

impl TabManager {
    pub fn new() -> Self { Self { tabs: vec![], active: 0, next_id: 1 } }

    pub fn add(&mut self, url: &str) -> TabId {
        let id = self.next_id;
        self.next_id += 1;
        self.tabs.push(Tab {
            id, title: "New Tab".into(), url: url.into(), state: TabState::Live,
            pinned: false, loading: true, can_back: false, can_forward: false,
            last_active: Instant::now(),
        });
        self.active = self.tabs.len() - 1;
        id
    }

    pub fn active_tab(&self) -> Option<&Tab> { self.tabs.get(self.active) }
    pub fn find_mut(&mut self, id: TabId) -> Option<&mut Tab> { self.tabs.iter_mut().find(|t| t.id == id) }

    /// Remove tab at `idx`; returns its id.
    pub fn close(&mut self, idx: usize) -> Option<TabId> {
        if idx >= self.tabs.len() { return None; }
        let t = self.tabs.remove(idx);
        if self.active >= self.tabs.len() && !self.tabs.is_empty() { self.active = self.tabs.len() - 1; }
        else if idx < self.active { self.active -= 1; }
        Some(t.id)
    }

    /// Live, non-active, non-pinned tabs idle longer than `after`.
    pub fn suspend_candidates(&self, after: Duration) -> Vec<TabId> {
        self.tabs.iter().enumerate()
            .filter(|(i, t)| *i != self.active && !t.pinned && t.state == TabState::Live
                             && t.last_active.elapsed() >= after)
            .map(|(_, t)| t.id).collect()
    }

    pub fn counts(&self) -> (usize, usize) {
        let live = self.tabs.iter().filter(|t| t.state == TabState::Live).count();
        (live, self.tabs.len() - live)
    }
}
