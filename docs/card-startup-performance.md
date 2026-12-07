# First-screen card startup on a real library

## Finding and change

The list query was a small part of startup. In the initial CPU/network profile it took about 22 ms, but began at 1,565 ms after navigation. App bootstrap waited for machine identification before starting catalog reads. Page initialization then fetched the media type, saved filters, pinned fields and page settings sequentially. Closed login, keyboard-shortcut and import dialogs also loaded code during startup; the import dialog read browse locations even while closed.

The change overlaps machine identification with catalog loading, reuses the app's existing media-type catalog (with an API fallback when absent), and starts the independent page reads together. Applying settings still waits for all required reads, including pinned fields used to validate custom-field sorts. Required normalization/filter-link writes retain their existing ordering before the first list request. The three closed dialogs now mount when opened; their shell command and hotkey handlers remain mounted in `Dialogs.vue`.

This does not change list queries, filter semantics, grouping, pagination, card payloads or thumbnail generation. No Rust component was added.

## Repeatable comparison

Use the running Vite UI and the running real-library backend. Save the transformed versions of the three affected modules **before editing**:

```sh
node scripts/bench-card-startup.mjs --snapshot --runs 1 --label baseline --out /tmp/mediachips-startup-compare
```

After editing, compare the captured modules with the current UI:

```sh
node scripts/bench-card-startup.mjs --runs 6 --label final --scroll --verify-dialogs --out /tmp/mediachips-startup-compare
```

The harness requires existing page settings and an existing unnamed filter context. It verifies that context before allowing its find-or-create lookup, redirects page-settings creation to the read-only lookup and wraps the result in the normal tuple, and intercepts settings writes, transcode cleanup and other non-read operations. It never submits import/login forms or starts processing jobs. Only endpoint paths, timings and hashes of ordered IDs/query bodies are retained; media names, paths and auth tokens are not recorded.

The old/new order alternates on each pair. Both variants use fresh headless Chromium contexts, 1440 × 900 viewport, the same backend, warm backend/OS caches and disabled browser HTTP cache (Playwright routing disables it). Only the three changed UI modules are frozen for the baseline; all other modules and the backend are shared. Frozen modules are served locally by the harness, which may give the baseline a small loading advantage.

Readiness samples visible card and loaded image DOM about every 50 ms, requires the visible card set to stabilize, and allows another animation frame. These are DOM/image readiness observations, not compositor paint timestamps. CPU profiling was done separately and is not enabled during comparison runs.

## Recorded results: 6 December 2026

One initial pair was discarded as warm-up; five pairs were measured. The library's saved settings were used: variable-height video cards, size 2.25, infinite scrolling, custom field 27 sorted descending. Each run loaded the same ordered 24 cards, with nine cards initially intersecting the viewport. The first list request body and the ordered IDs had identical hashes across all runs.

Medians before → after:

- First visible card: **1,632.5 → 1,574.9 ms** (57.6 ms / 3.5% lower).
- All visible card posters ready: **1,729.5 → 1,701.2 ms** (28.3 ms / 1.6% lower).
- First list request start: **1,447.3 → 1,345.0 ms** (102.3 ms earlier).
- List request duration: **27.2 → 26.9 ms**; no material backend-query change.
- Normal wheel-scroll frame-interval p95: **16.6 → 16.6 ms**.

Every scroll run moved 1,600 px down and returned to zero, using ten 160 px steps each way, 180 ms apart, with the pointer over the cards. There were no page exceptions. Keyboard shortcuts, import and login dialogs opened successfully in both variants; shortcut/import dialogs closed through their normal UI, and login was unlocked in the isolated test store without submitting credentials.

Samples and method details are in `card-startup-benchmark.json`. The first experimental harness used an incorrectly shaped page-settings response and measured a default 20-card page; those older results are excluded from this comparison.

## Interpretation and limits

The changes remove redundant request/wait work, but the measured end-to-end gain is small. Run times varied substantially with background activity, and differences of a few tens of milliseconds are close to the readiness sampling granularity. These samples do not establish a statistically reliable improvement on every launch.

Most remaining time is in loading/evaluating the development UI and mounting the surrounding Vue/Vuetify interface, rather than SQLite list execution. The separate dev profile loaded about 1,260 non-API resources and showed startup layout/render work. This was not a production bundle or the Electron window: do not extrapolate the 1.6-second total, module count or speedup to packaged builds. Image/audio/text grids, distant scrollbar jumps, and a large accumulated infinite-scroll DOM were not measured.
