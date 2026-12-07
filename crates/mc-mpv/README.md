# mc-mpv (Rust libmpv host)

Workspace crate that dynamically loads **libmpv** and embeds video into the Tauri
player frame. Mirrors the Electron N-API `MpvView` surface (`create` / `set_rect` /
`command` / `set_property` / `get_property` / `observe` / `on_event` / `destroy`).

The Tauri shell (`src-tauri`) depends on this crate on macOS/Windows and drives it
through `mpv_*` commands + the SPA `window.mpvAPI` shim. Production Electron still
uses [`native/mpv-view`](../../native/mpv-view) (same embedding strategies below).

## Embedding

| Platform | Method |
| -------- | ------ |
| **macOS** | OpenGL **render API** into a child `NSOpenGLView` (`vo=libmpv`). Modern libmpv removed Cocoa `wid`; without the render loop mpv opens a separate top-level window. |
| **Windows** | Child `HWND` + mpv **`wid`** (same idea as Electron). |

Tauri's separate player uses an opaque frame under a transparent overlay, so the
video surface lives in `player-frame` while the SPA UI stays in `player`.

## Prerequisites

- Rust stable (`rustup`)
- **macOS:** `brew install mpv` (provides `/opt/homebrew/lib/libmpv.2.dylib`)
- **Windows:** a matching `libmpv-2.dll`; set `MPV_LIB` or place it under
  `native/mpv-view/lib/`

libmpv is **never linked at build time** — only the ISC headers under
`native/mpv-view/include/mpv` are referenced conceptually; symbols are resolved
with `libloading` at runtime (same pattern as CLIP/llama in `mc-backend`).

**Dev** does not pack libmpv — Homebrew / `MPV_LIB` is enough for `tauri:dev` and
`spike:mpv-rust`. **Packaged macOS** reuses `scripts/bundle-libmpv.mjs` (via
`tauri-bundle-prep`, `--no-addon`) so the app ships under `<resources>/mpv` without
Homebrew. Windows DLL packaging is not automated yet.

## Lib search path

Same order as `resolveLibmpvPath` in `electron/mpvNative.ts`:

1. `MPV_LIB`
2. `{resourcesPath}/mpv/libmpv.2.dylib` or `libmpv-2.dll` / `mpv-2.dll`
3. Homebrew / `/usr/local` (macOS)
4. `native/mpv-view/lib/libmpv-2.dll` (Windows, cwd-relative)

## Licenses

libmpv and bundled deps (FFmpeg, …) are GPL/LGPL. The app is GPL-3.0; corresponding
sources: https://github.com/mpv-player/mpv and https://ffmpeg.org. Headers under
`native/mpv-view/include/mpv` are ISC. See also
[`native/mpv-view/README.md`](../../native/mpv-view/README.md).

## Run the DoD demo

```bash
# unit tests (pure helpers: resolve, tracks, throttle)
cargo test -p mc-mpv

# host window: open / play / pause / seek / events / resize
cargo run -p mc-mpv --example host_play --features host-play -- /path/to/video.mp4
# or
npm run spike:mpv-rust -- /path/to/video.mp4
```

Keys: **Space** play/pause · **←/→** seek ±5s · **q** quit.

## API sketch

```rust
use mc_mpv::{CreateOpts, MpvHost, ObserveKind, Rect};

let mut host = MpvHost::create(&window, &lib_path, CreateOpts::default())?;
host.on_event(|ev| println!("{}", ev.to_json_string()));
host.observe("time-pos", ObserveKind::Double);
host.set_rect(Rect::full(w, h));
host.command(&["loadfile", path, "replace"]);
host.set_property("pause", "yes");
host.destroy();
```
