# Website live demo

A static build of the real UI that runs in the visitor's browser on recorded sample data, with no backend.
Visitors click through the actual app: rating, favorites, tags and markers work for the session (kept in memory,
reset on reload). Adding media is hidden and Settings shows only language, appearance and viewing; features that need a server show a "Not available in the
demo" toast once per page load. The toast lists the unavailable features; the same explanation is
available by hovering or focusing the demo badge.

## Build it from the current code

```bash
npm run demo:build -- --profile "<library folder>" --only-roots "~/Movies/samples,~/Pictures/samples" --import "~/Movies/samples"
```

or set `MEDIA_CHIPS_DEMO_PROFILE` / `MEDIA_CHIPS_DEMO_ONLY_ROOTS` / `MEDIA_CHIPS_DEMO_IMPORT` once and run `npm run demo:build`. It builds the
UI and the backend from this checkout, records a copy of the demo library on that version, and builds
`dist-demo/`. Run it before each upload: the demo then always matches the latest app. Without a profile it
records the synthetic library below.

- `--profile` is either one library folder (`<data folder>/app_storage/<id>`, the one holding `db.sqlite`) or
  a whole data folder (`config.json` + `app_storage/`). A library folder is recorded alone in a fresh data
  folder, so the app's `config.json` (other libraries, API keys) never reaches the demo. Prefer it.
- `--only-roots` trims the **copy** to the media under those folders (`scripts/demo-library-prune.mjs`): tags
  no kept media uses, trashed tags, faces, folder filters and the saved filters built on them, empty playlists,
  history and remote sources go too. Use it when the library also holds media that must not be public.
- `--import` adds the files of those folders that the library lacks to the copy through the app's own
  Add media call (metadata, thumbnails), e.g. `--import "~/Movies/samples"`. Originals are only read.
- `--seed` (default `scripts/demo-library-seed.json`, `none` to skip) adds tags with colors, ratings, favorites
  and markers to the copy through the running server's API, keyed by file name without extension (the Pexels
  samples). It creates the starter Tags category when the library has none. Add an entry there for new sample files.
- The demo copy always turns off rating/favorite in card descriptions and the startup library-health toasts
  (`DEMO_SETTINGS` in `scripts/demo-library-prune.mjs`).
- `--video-height` (default 720, `0` keeps originals) re-encodes the videos with FFmpeg into small H.264 files;
  local originals are read directly.
Check the result with `npm run demo:preview` (http://localhost:4173), then upload `dist-demo/` (see Hosting).

## How it works

- `MEDIA_CHIPS_DEMO=1` builds (`npm run build:demo` -> `dist-demo/`) are always SFW and ship no PWA worker.
- `src/main.ts` calls `startDemoMode()` before the app is created. It installs the demo transport
  (`src/demo/demoTransport.ts`): a global axios adapter, a `fetch` wrapper and a silent `WebSocket` stand-in
  that answer `/api/*` from `demo/fixtures.json`.
  - Same request recorded -> that answer. Unrecorded body/query -> the first answer recorded for the route,
    except a later page of a list (`page` > 1), which comes back empty so infinite scroll ends.
  - `POST /api/update-config` (seen tips, language, zoom) -> kept in `localStorage` and laid over
    `GET /api/config`, so it survives a reload; library and license keys are refused.
  - Unrecorded write -> accepted in memory: `PUT /api/<Model>/<id>` field updates are laid over every later
    answer that holds that record, so a rating survives leaving the page. Writes that need a server (tasks,
    imports, backups, libraries, plugins, remote sources: `isDemoDeniedWrite`) -> 403 + toast.
  - Unrecorded read -> 404 + `[demo]` console warning.
- `src/demo/demoMode.ts` (`IS_DEMO_BUILD`, `DEMO_SETTINGS_TABS`) hides "Add media" and every Settings tab but
  General (language only), Appearance and Viewing.
- Files load through `<img>`/`<video>`, so `demo-sw.js` (service worker) answers `/api/get-file?url=…` and
  `/api/video/<id>` from `demo/files.json` -> `demo/files/*`. Range requests go to the static host.
- `src/demo/DemoBadge.vue` shows a "Live demo · Download" pill.

## Quick start with synthetic data

```bash
npm run demo:prepare
npm run demo:dev
```

`demo:prepare` generates 24 original landscape illustrations and eight six-second animated videos
locally using Sharp and FFmpeg, seeds tags, ratings, favorites, markers and a playlist in a new temporary
profile, and records the real API. It never reads a personal library and removes the generated profile
after recording. No downloads or third-party media licenses are needed. Output is `demo-data/` (gitignored).
For a profile you can inspect in the app, use `npm run demo:seed`; its path is printed at the end.

## Recording the data

1. In the real app, create a separate library profile just for the demo: freely licensed media only
   (Pexels/Pixabay/CC0, Blender open movies; short, small videos), tags, chips, markers, playlists, thumbnails.
   Do not use a personal profile: everything the pages show becomes public.
2. Record:

   ```bash
   npm run demo:record -- --profile "<demo profile data folder>"
   ```

   The profile is copied to a temp folder first, so the recording never writes to it. The script runs the real
   server on the copy, crawls up to `--pages` (default 30) pages reachable from Home in headless Chromium (hovering
   cards for previews, scrolling each grid to its end and opening the first item on each page), and writes
   `demo-data/` (gitignored). The home folder and profile path are replaced with `/home/demo` in all recorded data.
   Videos are shrunk to `--video-height` (FFmpeg); any still over 80 MB are skipped.
3. Check locally: `npm run demo:dev` (Vite dev server with the demo data) or
   `npm run build:demo && npm run demo:preview` (http://localhost:4173).
   Gaps show up as `[demo] no recorded response for …` in the console; visit those screens in the recorder
   (raise `--pages`) or record them by hand.

## Verify the static build

```bash
npm run build:demo
npm run demo:preview
# In another terminal, with no backend running:
npm run demo:smoke
```

The smoke check expects the generated synthetic library. It opens Home, checks the video and image
collections, plays a video, opens an image, and rejects uncaught browser errors or requests to another origin.

## Hosting

- Host `dist-demo/` at the **root of its own origin** (e.g. `demo.mediachips.app`): the router uses HTML5 history and
  the demo paths (`/demo/…`, `/demo-sw.js`) are absolute.
- The host must fall back to `index.html` for unknown paths (SPA) and support HTTP Range (video seeking).
- Apache / shared hosting (e.g. Reg.ru with ISPmanager): the build ships `dist-demo/.htaccess`
  (`src/demo/demo.htaccess`) with the SPA fallback and cache headers. Upload the folder's contents, dot files included.
- Embed it on the site with an `<iframe src="https://demo.mediachips.app/">` or a "Try the demo" link.

## Known limits

- Edits live only in the open tab; lists are not re-sorted or re-filtered by them.
- Filters, search and sorting return the first recorded list unless that exact request was recorded.
- Fixtures must be re-recorded after API changes (`isDemoFixtureSet` rejects other format versions).
