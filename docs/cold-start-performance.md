# Electron cold-start phase timeline

## Scope

True first launch: Electron main process → API child → splash → main window → renderer bootstrap → `isAppReady` (first content). This is separate from the post-navigation card harness in `card-startup-performance.md`.

Shared clock: `MEDIA_CHIPS_STARTUP_T0` (set in `main.ts`, passed to the API child and exposed to the renderer as `appInfo.startupT0`). Every process logs `[startup] <phase> (+Nms)` against that epoch.

## How to measure

Prepare a backend build and start the Vite UI (dev Electron path):

```sh
npm run dev
node scripts/compile.mjs --parallel backend main electron
node scripts/bench-cold-start.mjs --runs 3 --out docs
```

Parse an existing log:

```sh
node scripts/bench-cold-start.mjs --parse /path/to/cold-start.log --out docs
```

The harness kills Electron shortly after the `isAppReady` mark. Updater checks are disabled. Results land in `docs/cold-start-benchmark.json`. Packaged asar builds are not covered by the default Vite path (`--no-vite` loads the embedded UI when a production renderer is present).

## Critical-path changes (this pass)

1. **API ping before Pro settle** — `/api/ping` and `listen` no longer wait for media `COUNT(*)` or `machineIdSync`. Pro access initializes after listen; settled libraries skip the COUNT getter entirely; the OS fingerprint is lazy on first Pro/license read.
2. **Content barrier** — plugins bootstrap and machine-id run in parallel with catalogs but do not delay `markAppReady` / `router-view`.
3. **Shell weight** — `Dialogs` mounts with content (or earlier when the login gate is up); `InspectorPanel` and `ReviewMode` wait for `isAppReady`.

## Expected phase order

Electron: `electron process start` → `API process spawned` → `app.ready` → `splash shown` → `/api/ping ok` / `backend ready` → `main window created` → `main window revealed`

API: `config init` → `database open` → `ping+config ready` → `listening (ping available)` → `pro access ready` → settings/full API

Renderer: `vue mount / main-app-ready` → `settings ready` → `locale ready` → `shell ready` → `session …` → `catalogs start/end` → `isAppReady` (plugins/machineId may end after ready)

## Recorded results: 7 December 2026

Dev Electron + Vite on a ~190k media library (warm OS caches). Two cold process runs after Electron-native SQLite rebuild. Medians from `cold-start-benchmark.json`:

| Phase | Median |
| --- | ---: |
| splash shown | 165 ms |
| listening (ping available) | 689 ms |
| pro access ready | 690 ms |
| /api/ping ok | 1028 ms |
| main window revealed | 1339 ms |
| shell ready | 1581 ms |
| catalogs start (∥ plugins) | 1603 ms |
| isAppReady | 1752 ms |

`pro access ready` is ~1 ms after listen on a settled library (no media COUNT). Plugins and catalogs start together; `machineId end` / `plugins end` can finish after `isAppReady`. Packaged asar and cold-disk boots were not measured.
