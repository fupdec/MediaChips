# Website live demo (prototype)

A static build of the UI that runs in the visitor's browser on recorded sample data, with no backend.
Visitors can click through the interface; anything that would change data shows a "Not available in the demo" toast.

## How it works

- `MEDIA_CHIPS_DEMO=1` builds (`npm run build:demo` -> `dist-demo/`) are always SFW and ship no PWA worker.
- `src/main.ts` calls `startDemoMode()` before the app is created. It installs the demo transport
  (`src/demo/demoTransport.ts`): a global axios adapter, a `fetch` wrapper and a silent `WebSocket` stand-in
  that answer `/api/*` from `demo/fixtures.json`.
  - Same request recorded -> that answer. Unrecorded body/query -> the first answer recorded for the route.
  - Unrecorded write (POST/PUT/PATCH/DELETE) -> 403 + toast. Unrecorded read -> 404 + `[demo]` console warning.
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
   server on the copy, crawls up to `--pages` (default 30) pages reachable from Home in headless Chromium, and writes
   `demo-data/` (gitignored). The home folder and profile path are replaced with `/home/demo` in all recorded data.
   Videos over 80 MB are skipped.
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
- Embed it on the site with an `<iframe src="https://demo.mediachips.app/">` or a "Try the demo" link.

## Known prototype limits

- Read-only: edits (tags, rating, markers) are refused; an in-memory edit layer is the next phase.
- Filters, search and sorting return the first recorded list unless that exact request was recorded.
- Fixtures must be re-recorded after API changes (`isDemoFixtureSet` rejects other format versions).
