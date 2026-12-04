//! egui browser chrome: tab strip, toolbar, omnibox, settings, command palette.
use crate::engine::{self, Engine, EngineEvent, ViewOptions};
use crate::omnibox;
use crate::plugins::{Action, KeyCombo, PluginCtx, PluginHost};
use crate::settings::*;
use crate::tabs::{TabId, TabManager, TabState};
use eframe::egui::{self, Key, RichText};
use std::time::{Duration, Instant};

// Egui reports viewport geometry in logical points, matching Wry's logical
// child-view bounds. Keep these in sync with the two chrome panels below.
const TOP_CHROME_HEIGHT: f32 = 110.0;
const BOTTOM_STATUS_HEIGHT: f32 = 24.0;
const TAB_ROW_HEIGHT: f32 = 38.0;
const ADDRESS_ROW_HEIGHT: f32 = 48.0;

pub struct BrowserApp {
    engine: Box<dyn Engine>,
    tabs: TabManager,
    settings: Settings,
    plugins: PluginHost,
    omnibox: String,
    focus_omnibox: bool,
    show_settings: bool,
    show_performance: bool,
    show_palette: bool,
    palette_query: String,
    perm_host_input: String,
    ua_input: String,
    toast: Option<(String, Instant)>,
    last_sweep: Instant,
}

impl BrowserApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = Settings::load();
        let plugins = PluginHost::with_defaults();
        let mut engine = engine::create_engine();
        engine.set_new_tab_data(settings.bookmarks.clone(), settings.history.clone(), settings.search_template.clone());
        engine.set_request_filter(plugins.request_filter());
        let mut init_script = plugins.init_script();
        let extensions_dir = dirs::config_dir().map(|d| d.join("patina").join("extensions"));
        if let Some(dir) = &extensions_dir {
            let _ = std::fs::create_dir_all(dir);
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|s| s.to_str()) == Some("js") {
                        if let Ok(script) = std::fs::read_to_string(path) { init_script.push_str("\n"); init_script.push_str(&script); }
                    }
                }
            }
        }
        engine.set_init_script(init_script);

        let mut app = Self {
            ua_input: settings.custom_user_agent.clone().unwrap_or_default(),
            engine, tabs: TabManager::new(), settings, plugins,
            omnibox: String::new(), focus_omnibox: false, show_settings: false, show_performance: false,
            show_palette: false, palette_query: String::new(), perm_host_input: String::new(),
            toast: None, last_sweep: Instant::now(),
        };
        app.apply_theme(&cc.egui_ctx);

        let urls: Vec<String> = match app.settings.startup {
            Startup::NewTab => vec!["about:blank".into()],
            Startup::Homepage => vec![app.settings.homepage.clone()],
            Startup::RestoreSession if !app.settings.last_session.is_empty() => app.settings.last_session.clone(),
            Startup::RestoreSession => vec!["about:blank".into()],
        };
        for u in urls { app.open_tab(&u); }
        app
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        ctx.set_visuals(match self.settings.theme { Theme::Dark => egui::Visuals::dark(), Theme::Light => egui::Visuals::light() });
    }

    fn view_opts(&self) -> ViewOptions { ViewOptions { user_agent: self.settings.custom_user_agent.clone() } }

    // ---------------------------------------------------------------- tabs
    fn open_tab(&mut self, url: &str) {
        if let Some(prev) = self.tabs.active_tab().map(|t| t.id) { self.deactivate(prev); }
        let id = self.tabs.add(url);
        let opts = self.view_opts();
        self.engine.create_view(id, url, &opts);
        self.focus_omnibox = url == "about:blank";
    }

    /// Previously-active tab goes to background: hide + optionally throttle.
    fn deactivate(&mut self, id: TabId) {
        if let Some(t) = self.tabs.find_mut(id) { t.last_active = Instant::now(); }
        self.engine.set_visible(id, false);
        self.engine.set_throttled(id, self.settings.perf.throttle_background);
    }

    fn switch_to(&mut self, idx: usize) {
        if idx >= self.tabs.tabs.len() || idx == self.tabs.active { return; }
        if let Some(prev) = self.tabs.active_tab().map(|t| t.id) { self.deactivate(prev); }
        self.tabs.active = idx;
        self.activate_current();
    }

    /// Make the active tab live and visible (wakes it if it was suspended).
    fn activate_current(&mut self) {
        let opts = self.view_opts();
        if let Some(t) = self.tabs.tabs.get_mut(self.tabs.active) {
            t.last_active = Instant::now();
            let (id, url) = (t.id, t.url.clone());
            if t.state == TabState::Suspended {
                t.state = TabState::Live;
                t.loading = true;
                self.engine.create_view(id, &url, &opts);
            }
            self.engine.set_throttled(id, false);
            self.engine.set_visible(id, true);
        }
    }

    fn close_tab(&mut self, idx: usize) {
        if let Some(id) = self.tabs.close(idx) { self.engine.destroy_view(id); }
        if self.tabs.tabs.is_empty() { self.open_tab("about:blank"); }
        else { self.activate_current(); }
    }

    /// Suspend idle background tabs (the RAM saver).
    fn sweep_suspend(&mut self) {
        let secs = self.settings.perf.suspend_after_secs;
        if secs == 0 { return; }
        for id in self.tabs.suspend_candidates(Duration::from_secs(secs)) {
            self.engine.destroy_view(id);
            if let Some(t) = self.tabs.find_mut(id) { t.state = TabState::Suspended; t.can_back = false; t.can_forward = false; }
        }
    }

    // ------------------------------------------------------------- actions
    fn apply(&mut self, ctx: &egui::Context, a: Action) {
        let active = self.tabs.active_tab().map(|t| t.id);
        match a {
            Action::NewTab(u) => self.open_tab(&u),
            Action::Navigate(u) => if let Some(id) = active { self.engine.navigate(id, &u); },
            Action::CloseTab => { let i = self.tabs.active; self.close_tab(i); }
            Action::Reload => if let Some(id) = active { self.engine.reload(id); },
            Action::Back => if let Some(id) = active { self.engine.back(id); },
            Action::Forward => if let Some(id) = active { self.engine.forward(id); },
            Action::NextTab => { let n = self.tabs.tabs.len(); if n > 0 { self.switch_to((self.tabs.active + 1) % n); } }
            Action::FocusOmnibox => self.focus_omnibox = true,
            Action::TogglePalette => { self.show_palette = !self.show_palette; self.palette_query.clear(); }
            Action::ToggleSettings => self.show_settings = !self.show_settings,
            Action::RunJs(s) => if let Some(id) = active { self.engine.run_js(id, &s); },
            Action::Toast(m) => self.toast = Some((m, Instant::now())),
        }
        ctx.request_repaint();
    }

    fn run_command(&mut self, ctx: &egui::Context, id: &str) {
        let pctx = PluginCtx { active_url: self.tabs.active_tab().map(|t| t.url.clone()) };
        for a in self.plugins.run_command(id, &pctx) { self.apply(ctx, a); }
    }

    fn handle_engine_events(&mut self, ctx: &egui::Context) {
        for ev in self.engine.poll() {
            match ev {
                EngineEvent::Url(id, u) => {
                    if let Some(t) = self.tabs.find_mut(id) { t.url = u.clone(); }
                    let scripts = self.plugins.page_load_scripts(&u);
                    for s in scripts { self.engine.run_js(id, &s); }
                }
                EngineEvent::Title(id, s) => if let Some(t) = self.tabs.find_mut(id) { t.title = s; },
                EngineEvent::Loading(id, l) => if let Some(t) = self.tabs.find_mut(id) { t.loading = l; },
                EngineEvent::NavState { id, can_back, can_forward } =>
                    if let Some(t) = self.tabs.find_mut(id) { t.can_back = can_back; t.can_forward = can_forward; },
                EngineEvent::NavigateText(id, text) => {
                    if self.tabs.active_tab().map(|t| t.id) == Some(id) {
                        let target = omnibox::resolve(&text, &self.settings.search_template);
                        self.engine.navigate(id, &target);
                    }
                }
                EngineEvent::Key { shift, key } => {
                    if let Some(cmd) = self.plugins.command_for_key(&KeyCombo::new(true, shift, &key)) {
                        self.run_command(ctx, &cmd);
                    }
                }
                EngineEvent::Blocked(_, u) => self.toast = Some((format!("Blocked: {u}"), Instant::now())),
            }
        }
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let combos: Vec<KeyCombo> = ctx.input(|i| i.events.iter().filter_map(|e| match e {
            egui::Event::Key { key, pressed: true, modifiers, repeat: false, .. } if modifiers.command =>
                Some(KeyCombo::new(true, modifiers.shift, &key.name().to_lowercase())),
            _ => None }).collect());
        for c in combos {
            if let Some(cmd) = self.plugins.command_for_key(&c) { self.run_command(ctx, &cmd); }
        }
    }

    fn save_session(&mut self) {
        self.settings.last_session = self.tabs.tabs.iter().map(|t| t.url.clone()).filter(|u| u != "about:blank").collect();
        self.settings.save();
    }
}

impl eframe::App for BrowserApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.handle_engine_events(ctx);
        self.handle_keys(ctx);
        if self.last_sweep.elapsed() > Duration::from_secs(5) { self.sweep_suspend(); self.last_sweep = Instant::now(); }
        ctx.request_repaint_after(Duration::from_millis(500)); // keeps timers/events ticking when idle

        let mut actions: Vec<Action> = vec![];
        let mut switch: Option<usize> = None;
        let mut close: Option<usize> = None;
        // Keep the tabs and address field in one measured chrome panel. This
        // gives egui one clear boundary between browser controls and page area.
        egui::TopBottomPanel::top("browser_chrome")
            .exact_height(TOP_CHROME_HEIGHT)
            .show(ctx, |ui| {
                let drag = ui.interact(ui.max_rect(), ui.id().with("drag"), egui::Sense::drag());
                if drag.drag_started() { ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag); }
                ui.vertical(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), TAB_ROW_HEIGHT),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            #[cfg(target_os = "macos")]
                            ui.add_space(76.0);
                            egui::ScrollArea::horizontal().auto_shrink([true, true]).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    for (i, t) in self.tabs.tabs.iter().enumerate() {
                                        let mut label: String = t.title.chars().take(20).collect();
                                        if t.state == TabState::Suspended { label = format!("[zzz] {label}"); }
                                        if t.pinned { label = format!("* {label}"); }
                                        if ui.selectable_label(i == self.tabs.active, label).clicked() { switch = Some(i); }
                                        if ui.small_button("×").clicked() { close = Some(i); }
                                        ui.add_space(4.0);
                                    }
                                    if ui.button("＋").clicked() { actions.push(Action::NewTab("about:blank".into())); }
                                });
                            });
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), ADDRESS_ROW_HEIGHT),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let (cb, cf) = self.tabs.active_tab().map(|t| (t.can_back, t.can_forward)).unwrap_or((false, false));
                            if ui.add_enabled(cb, egui::Button::new("‹")).clicked() { actions.push(Action::Back); }
                            if ui.add_enabled(cf, egui::Button::new("›")).clicked() { actions.push(Action::Forward); }
                            if ui.button("↻").clicked() { actions.push(Action::Reload); }
                            let width = (ui.available_width() - 84.0).max(120.0);
                            let r = ui.add_sized([width, ui.spacing().interact_size.y], egui::TextEdit::singleline(&mut self.omnibox).hint_text("Search or enter address"));
                            if self.focus_omnibox { r.request_focus(); self.focus_omnibox = false; }
                            if !r.has_focus() { if let Some(t) = self.tabs.active_tab() { self.omnibox = t.url.clone(); } }
                            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) { actions.push(Action::Navigate(omnibox::resolve(&self.omnibox, &self.settings.search_template))); }
                            if ui.button("⋯").clicked() { actions.push(Action::TogglePalette); }
                            if ui.button("⚙").clicked() { actions.push(Action::ToggleSettings); }
                        },
                    );
                });
            });
        // ---- status bar
        egui::TopBottomPanel::bottom("status").exact_height(BOTTOM_STATUS_HEIGHT).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let (live, sus) = self.tabs.counts();
                ui.label(format!("engine: {} | live tabs: {live} | suspended: {sus} | plugins: {}",
                    self.engine.name(), self.plugins.plugin_names().join(", ")));
                if let Some((m, at)) = &self.toast {
                    if at.elapsed() < Duration::from_secs(4) { ui.separator(); ui.label(RichText::new(m).strong()); }
                }
            });
        });

        // ---- content area
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let rect = ui.available_rect_before_wrap();
            if let Some(id) = self.tabs.active_tab().map(|t| t.id) {
                // Native web views draw above egui, so hide while overlays are open.
                let overlay = self.show_settings || self.show_palette || self.show_performance;
                // screen_rect is in logical points. Recompute every frame so
                // resize and Retina scale changes keep the native child view
                // between the fixed browser chrome and status bar.
                let viewport = ctx.screen_rect();
                let page_height = (viewport.height() - TOP_CHROME_HEIGHT - BOTTOM_STATUS_HEIGHT).max(0.0);
                self.engine.set_bounds(id, 0.0, TOP_CHROME_HEIGHT, viewport.width(), page_height);
                self.engine.set_visible(id, !overlay);
                if !self.engine.renders_natively() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(rect.height() * 0.3);
                        ui.label("No rendering engine attached (NullEngine)");
                    });
                } else if overlay {
                    ui.vertical_centered(|ui| { ui.add_space(rect.height() * 0.3); ui.label("(page hidden while a panel is open)"); });
                }
            }
        });

        // Build newly queued native views only after this frame has supplied
        // their real content bounds. Creating them before layout used a 1×1
        // fallback at the window origin and could cover the browser controls.
        self.engine.pump(frame);

        self.settings_window(ctx);
        if self.show_performance {
            egui::Window::new("Performance monitor").open(&mut self.show_performance).show(ctx, |ui| {
                let (live, suspended) = self.tabs.counts();
                ui.label(format!("Tabs: {} total · {live} active · {suspended} suspended", self.tabs.tabs.len()));
                let loading = self.tabs.tabs.iter().filter(|t| t.loading).count();
                ui.label(format!("Pages loading: {loading}"));
                ui.label(format!("Engine: {}", self.engine.name()));
                ui.label("Background tabs suspend based on your Performance settings.");
            });
        }
        self.palette_window(ctx, &mut actions);

        if let Some(i) = close { self.close_tab(i); }
        if let Some(i) = switch { self.switch_to(i); }
        for a in actions { self.apply(ctx, a); }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { self.save_session(); }
}

impl BrowserApp {
    fn palette_window(&mut self, ctx: &egui::Context, _actions: &mut Vec<Action>) {
        if !self.show_palette { return; }
        if ctx.input(|i| i.key_pressed(Key::Escape)) { self.show_palette = false; return; }
        let q = self.palette_query.to_lowercase();
        let cmds: Vec<_> = self.plugins.all_commands().into_iter()
            .filter(|c| q.is_empty() || c.title.to_lowercase().contains(&q)).collect();
        let mut run: Option<String> = None;
        egui::Window::new("Command palette").anchor(egui::Align2::CENTER_TOP, [0.0, 80.0])
            .collapsible(false).resizable(false).show(ctx, |ui| {
                let r = ui.text_edit_singleline(&mut self.palette_query);
                r.request_focus();
                if ui.input(|i| i.key_pressed(Key::Enter)) { run = cmds.first().map(|c| c.id.clone()); }
                for c in &cmds { if ui.selectable_label(false, &c.title).clicked() { run = Some(c.id.clone()); } }
            });
        if let Some(id) = run { self.show_palette = false; self.run_command(ctx, &id); }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings { return; }
        let mut open = true;
        let mut changed = false;
        egui::Window::new("Settings").open(&mut open).default_width(460.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("Appearance & startup");
                ui.horizontal(|ui| { ui.label("Theme");
                    changed |= ui.selectable_value(&mut self.settings.theme, Theme::Dark, "Dark").changed();
                    changed |= ui.selectable_value(&mut self.settings.theme, Theme::Light, "Light").changed(); });
                ui.horizontal(|ui| { ui.label("On startup");
                    changed |= ui.selectable_value(&mut self.settings.startup, Startup::NewTab, "New tab").changed();
                    changed |= ui.selectable_value(&mut self.settings.startup, Startup::Homepage, "Homepage").changed();
                    changed |= ui.selectable_value(&mut self.settings.startup, Startup::RestoreSession, "Restore").changed(); });
                ui.horizontal(|ui| { ui.label("Homepage"); changed |= ui.text_edit_singleline(&mut self.settings.homepage).changed(); });
                ui.horizontal(|ui| { ui.label("Search URL"); changed |= ui.text_edit_singleline(&mut self.settings.search_template).changed(); });

                ui.separator(); ui.heading("Display");
                ui.separator(); ui.heading("User agent (applies on restart)");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut self.ua_input);
                    if ui.button("Apply").clicked() {
                        self.settings.custom_user_agent = if self.ua_input.trim().is_empty() { None } else { Some(self.ua_input.clone()) };
                        changed = true;
                    }
                });

                ui.separator(); ui.heading("Performance");
                let p = &mut self.settings.perf;
                changed |= ui.add(egui::Slider::new(&mut p.suspend_after_secs, 0..=3600).text("suspend idle tabs after (s, 0=never)")).changed();
                changed |= ui.checkbox(&mut p.throttle_background, "Throttle background tabs").changed();
                changed |= ui.add(egui::Slider::new(&mut p.cache_size_mb, 0..=2048).text("disk cache MB")).changed();
                changed |= ui.add(egui::Slider::new(&mut p.max_renderer_processes, 0..=16).text("max renderer processes (0=default)")).changed();
                changed |= ui.add(egui::Slider::new(&mut p.js_heap_limit_mb, 0..=4096).text("JS heap limit MB (0=default)")).changed();
                changed |= ui.checkbox(&mut p.low_memory_mode, "Low-memory mode").changed();
                ui.label("Process/cache/heap options take effect on next launch.");

                ui.separator(); ui.heading("Extensions");
                let ext_dir = dirs::config_dir().map(|d| d.join("patina").join("extensions"));
                ui.label("Patina loads local JavaScript user scripts at page start.");
                if let Some(path) = ext_dir { ui.label(path.display().to_string()); }
                ui.label("Put .js files in this folder, then restart Patina. Only install scripts you trust.");

                ui.separator(); ui.heading("Per-site permissions");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut self.perm_host_input);
                    if ui.button("Add site").clicked() && !self.perm_host_input.trim().is_empty() {
                        self.settings.site_permissions.entry(self.perm_host_input.trim().to_string()).or_default();
                        self.perm_host_input.clear(); changed = true;
                    }
                });
                let mut remove: Option<String> = None;
                for (host, sp) in self.settings.site_permissions.iter_mut() {
                    ui.collapsing(host.clone(), |ui| {
                        for (name, slot) in [("Camera", &mut sp.camera), ("Microphone", &mut sp.microphone),
                                             ("Location", &mut sp.location), ("Notifications", &mut sp.notifications)] {
                            ui.horizontal(|ui| { ui.label(name);
                                for (p, l) in [(Permission::Ask, "Ask"), (Permission::Allow, "Allow"), (Permission::Block, "Block")] {
                                    changed |= ui.selectable_value(slot, p, l).changed();
                                } });
                        }
                        if ui.button("Remove").clicked() { remove = Some(host.clone()); }
                    });
                }
                if let Some(h) = remove { self.settings.site_permissions.remove(&h); changed = true; }
            });
        });
        if changed { self.apply_theme(ctx); self.settings.save(); }
        self.show_settings = open;
    }
}
