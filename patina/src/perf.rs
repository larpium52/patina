//! Translate performance/customization settings into Chromium switches.
//! These are applied in `on_before_command_line_processing` for CEF.
use crate::settings::Settings;

pub fn chromium_switches(s: &Settings) -> Vec<(String, Option<String>)> {
    let p = &s.perf;
    let mut v: Vec<(String, Option<String>)> = vec![];
    if p.max_renderer_processes > 0 {
        v.push(("renderer-process-limit".into(), Some(p.max_renderer_processes.to_string())));
    }
    if p.cache_size_mb > 0 {
        v.push(("disk-cache-size".into(), Some((p.cache_size_mb as u64 * 1024 * 1024).to_string())));
    }
    if p.js_heap_limit_mb > 0 {
        v.push(("js-flags".into(), Some(format!("--max-old-space-size={}", p.js_heap_limit_mb))));
    }
    if p.low_memory_mode {
        v.push(("enable-low-end-device-mode".into(), None));
    }
    if p.throttle_background {
        // Keep Chromium's own background throttling on (default) and make sure
        // occluded windows are not treated as visible.
        v.push(("enable-features".into(), Some("CalculateNativeWinOcclusion".into())));
    } else {
        v.push(("disable-background-timer-throttling".into(), None));
    }
    if let Some(ua) = &s.custom_user_agent {
        v.push(("user-agent".into(), Some(ua.clone())));
    }
    v
}
