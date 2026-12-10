# CEF Chromium spike (no Electron, no WKWebView)

Minimal Rust app that opens a **Chromium** window via
[CEF](https://bitbucket.org/chromiumembedded/cef) / [`cef-rs`](https://github.com/tauri-apps/cef-rs).
Adapted from the upstream `cefsimple` example.

Default URL: `chrome://version/` (so you can see the engine). Override with `--url=https://example.com`.

## Prerequisites (macOS)

```bash
brew install cmake ninja
```

## macOS one-shot

```bash
cd spikes/cef-chromium
./run-macos.sh
```

What it does:

1. Downloads the matching CEF binary build into `~/.local/share/cef` (once, ~200 MB).
2. Builds `cefsimple` + macOS helper (`cmake`/`ninja` compile the CEF wrapper).
3. Bundles `target/bundle/cefsimple.app` (framework + helpers).
4. Opens the app.

## Manual steps

```bash
export CEF_PATH="$HOME/.local/share/cef"
cargo install export-cef-dir --locked
export-cef-dir --force "$CEF_PATH"
export DYLD_FALLBACK_LIBRARY_PATH="$CEF_PATH:$CEF_PATH/Chromium Embedded Framework.framework/Libraries${DYLD_FALLBACK_LIBRARY_PATH:+:$DYLD_FALLBACK_LIBRARY_PATH}"

cargo build
cargo run --bin bundle-cef-app --manifest-path <(echo)  # use the cef crate bin:
cargo run -p cef --bin bundle-cef-app -- cefsimple -o target/bundle \
  || $(cargo metadata --format-version 1 | …)  # prefer ./run-macos.sh
open target/bundle/cefsimple.app
```

`./run-macos.sh` wraps the above.

## Point it at the MediaChips frontend

In one terminal (repo root):

```bash
npm run dev          # Vite → http://localhost:3000
# backend already on :12321, or: npm run server
```

Then open CEF with that URL:

```bash
open spikes/cef-chromium/target/bundle/cefsimple.app --args --url=http://localhost:3000/
```

Or rebuild+open in one go:

```bash
cd spikes/cef-chromium
./run-macos.sh http://localhost:3000/
```

CEF is Chromium, so `/api` proxied by Vite works the same as in a Chrome tab. There is **no** Electron/Tauri IPC yet — desktop-only features (native player, traffic lights, file dialogs) will not work until wired.

## Not for production

This spike only answers: “can we host our UI in Chromium from Rust without Electron?”
Wiring into MediaChips / Tauri is a separate step (IPC, local Vite URL, helpers, notarization).
