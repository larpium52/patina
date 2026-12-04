# Patina (prototype browser)

Native Rust browser chrome (egui/eframe) around a swappable engine trait.

**Status:** pages render through `wry` (src/engine/wry_backend.rs): one
native web view per tab embedded in the egui window. macOS = WKWebView
(WebKit, not Chromium), Windows = WebView2 (Chromium). A CEF backend remains a
skeleton (src/engine/cef_backend.rs). `NullEngine` is still available for UI-only work
(`engine::create_engine`).

Known limits: native views draw above egui, so the page hides while Settings /
palette are open; back/forward enablement is approximate; sub-resource ad
blocking is a JS shim (no request interception on WKWebView); Linux needs X11 + GTK libs.

## Build & run (shell only)
```sh
cd patina-browser-fixed
cargo run --release
```
Shortcuts (Cmd on macOS, Ctrl elsewhere): T new tab, W close, E next tab,
L address bar, R reload, K command palette, `,` settings.

## Layout
| File | Role |
|---|---|
| `src/app.rs` | egui chrome, action dispatch, settings & palette windows |
| `src/engine/mod.rs` | `Engine` trait, events, request filter type |
| `src/engine/wry_backend.rs` | real rendering via OS web view (default) |
| `src/engine/null.rs` | placeholder engine |
| `src/engine/cef_backend.rs` | CEF integration plan (OSR, subprocess, handlers) |
| `src/tabs.rs` | tab model, suspension candidates |
| `src/plugins.rs` | plugin trait, host, built-in/adblock/page-tools plugins |
| `src/settings.rs` | persisted settings (`<config dir>/rust-browser/settings.json`) |
| `src/perf.rs` | settings -> Chromium command-line switches |

## Memory strategy
- Tabs idle > `suspend_after_secs` (default 300s) have their engine view
  destroyed (renderer process freed); clicking recreates it. Pinned/active exempt.
- Hidden tabs are throttled immediately (`set_throttled`).
- `perf::chromium_switches` caps renderers, disk cache, V8 heap, enables
  low-end-device mode.

## Writing a plugin
Implement `plugins::Plugin` and call `PluginHost::register`. Plugins return
`Action`s (never touch the UI), contribute palette commands/keybindings,
supply a `RequestFilter` (return `false` to block), and can return scripts
for `on_page_load`. See `AdBlockPlugin`.

## User-script extensions
Patina also loads local JavaScript user scripts from
`~/Library/Application Support/patina/extensions` on macOS (or the equivalent
Patina config directory on other platforms). Create the folder if needed, put
`.js` files there, and restart Patina. Scripts run at document start in every
page. This is an early user-script extension API, not Chrome/Firefox Web Store
extension compatibility; only use scripts you trust.

## Attaching CEF (next steps)
1. Uncomment the `cef` dependency/feature in `Cargo.toml` (pin the version).
2. Follow the numbered plan in `src/engine/cef_backend.rs`. Key hurdles: CEF
   subprocess entry at the top of `main()`, a macOS app/helper bundle, and
   uploading OSR frames to an egui texture plus input forwarding.
3. Return the CEF engine from `engine::create_engine()`.
Windows-only alternative: WebView2 via `webview2-com` (smaller footprint).

## Troubleshooting
- Config lives in `~/Library/Application Support/patina/settings.json` (macOS).
- Cmd+L/T/W/R/K/E/, are forwarded out of pages so shortcuts keep working
  after you click inside a site. Cmd+L focuses the address bar only if the
  shell has focus (click the toolbar once).
