//! CEF backend — SKELETON, not wired up. Read this before implementing.
//!
//! Plan (windowless / off-screen rendering, so pages draw inside the egui UI):
//!  1. Add the `cef` crate (tauri-apps/cef-rs) and download CEF binaries
//!     (the crate ships an `export-cef-dir` helper; see its README). Set
//!     `CEF_PATH` to the extracted dir.
//!  2. Subprocess: CEF re-launches your executable for renderer/GPU/utility
//!     processes. At the very top of `main()`, call `cef::execute_process(..)`
//!     and return immediately if it returns >= 0. On macOS this requires a
//!     helper .app bundle layout ("rust-browser Helper.app", etc.), and the
//!     main app must be bundled too; plain `cargo run` will not work on macOS
//!     without that bundle step.
//!  3. `cef::initialize(..)` with `windowless_rendering_enabled = true`,
//!     `multi_threaded_message_loop = false`, a `root_cache_path`, and
//!     `external_message_pump = true`. Pump with `cef::do_message_loop_work()`
//!     once per egui frame (call ctx.request_repaint() from OnScheduleMessagePumpWork).
//!  4. In `on_before_command_line_processing`, append `crate::perf::chromium_switches(&settings)`.
//!  5. Per tab: `browser_host_create_browser(window_info{windowless=true}, client, url, ..)`.
//!     - RenderHandler::on_paint  -> copy BGRA buffer into `Frame`
//!     - RenderHandler::get_view_rect -> size from `set_bounds()`
//!     - LoadHandler / DisplayHandler -> emit EngineEvent::{Loading,Url,Title,NavState}
//!     - ResourceRequestHandler::on_before_resource_load -> call `RequestFilter`;
//!       return RV_CANCEL when it says block (this is where ad blocking happens)
//!     - PermissionHandler -> consult `Settings::permission_for(host, kind)`
//!     - destroy_view = `browser.get_host().close_browser(true)` (suspension)
//!     - set_visible = `host.was_hidden(!visible)`
//!     - set_throttled = `host.set_windowless_frame_rate(1 or 30)`
//!     - run_js = `browser.get_main_frame().execute_java_script(..)`
//!  6. Forward egui pointer/keyboard/scroll events to `host.send_mouse_*_event` /
//!     `send_key_event` for the content rect (not implemented in the shell yet).
//!
//! Alternative: WebView2 (Windows) via the `webview2-com` crate gives the same
//! engine with a much smaller footprint, but is Windows-only and renders into a
//! child HWND instead of a texture.
//!
//! Until implemented, `engine::create_engine()` returns the `NullEngine`.
