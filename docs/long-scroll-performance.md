# Long scrolling: measured shells for distant media cards

## Scope and lifecycle

Media items on the regular `RetainedItem` path retain a lightweight layout shell and unmount distant Item.vue trees. That covers standard cards (view 1, including grouped grids), timeline (view 2), list (view 5), and lean image-only cards when they stay below the virtual-grid threshold. The shell keeps the last measured stretched row height as a minimum, allowing a progressively completed row to grow to the height of its tallest card. There are no estimated head spacers or scroll-position corrections. Suspended shells keep the `.item` class for keyboard/nav selectors but omit `item-media`, so line-grid margins are not stacked on top of the already-measured min-height.

One IntersectionObserver and one ResizeObserver are shared per scroll root. Cards within 1,600 px above/below the viewport stay mounted. Distant cards get a 500 ms settling period before eviction; loading fonts postpone eviction. Returning nearby cancels pending eviction and restores current card data. This releases nested components, their reactive effects, event subscriptions and preview elements. Observer registrations and pending timers are removed when shells are disposed.

Focused controls, active drags, open controls, expanded pinned metadata, expanded previews and context-menu targets remain mounted. Metadata expansion is exposed through aria-expanded. A changed grid width invalidates retained row heights even when individual card widths barely change. A changed shell width also restores the real card to remeasure wrapped metadata before it can sleep again; resizing can therefore temporarily remount many cards. This change does not promise a constant-memory resize operation.

Fixed-height virtual grids, image masonry/squares and tag cards keep their existing rendering policies and do not use this eviction path. Loaded media records and one shell/component per loaded card still grow with infinite scrolling. This reduces retained work substantially without claiming constant total DOM or process memory.

## Repeatable real-library comparison

Use running Vite and backend processes with existing infinite-scroll page settings. API reads are forwarded to the selected backend. Saved shuffle sorting requires `--sort-id`, which changes sorting only in the disposable test browser. `--view 1|2|5` selects standard cards, timeline or list in the disposable browser without writing page settings. Before changing LayoutItems.vue, capture its transformed module:

```sh
node scripts/bench-long-scroll.mjs --snapshot
```

After the change:

```sh
node scripts/bench-long-scroll.mjs --runs 3 --count 1200 --verify-interactions
# Timeline (primary win for heavier Item.vue trees):
node scripts/bench-long-scroll.mjs --view 2 --runs 1 --count 1200 --sort-id --verify-interactions
# For the running Electron backend, with browser-only ID sorting:
node scripts/bench-long-scroll.mjs --backend http://127.0.0.1:12322 --sort-id --runs 1 --count 1200 --verify-interactions
```

The script alternates frozen/current LayoutItems.vue modules in fresh headless Chromium contexts. Other modules, CSS and the backend are shared. API calls are routed to the selected backend. The existing unnamed saved-filter context is checked before its lookup; page-setting creation is replaced with the preflight read. Settings writes, thumbnail-processing jobs and other non-read actions are blocked. No login/import forms are submitted. Results contain counts, geometry and hashes of ordered IDs, with no media names or paths.

Each run incrementally loads the real library by seeking the end of loaded data, retaining all loaded records, and samples DOM counts and CDP JSHeapUsedSize after forced garbage collection. It then returns to five earlier scroll positions and asserts restored card content, visible-anchor offsets and total list height. Optional interaction checks resize the viewport and restore its original width, then check expanded metadata across a distant scroll and return when a collapse toggle exists. Both variants must load identical ordered IDs.

This is a retained-DOM/JS-heap stress test, not a smooth-wheel FPS benchmark. JS heap does not include decoded-image, GPU, native or complete Electron process memory. Development modules and the application's surrounding interface contribute to every sample. Cold startup, production/Electron packaging, all media types and every layout are outside these measurements.

## Results — standard cards (view 1)

Recorded 7 December 2026 in headless Chromium 149.0.7827.55, 1440 × 900 viewport, a real 20,919-item video library, standard cards at size 2.02 and browser-only ascending ID sorting. One completed before/after pair loaded the same ordered 1,200 cards. Earlier diagnostic runs are excluded; these are observations from one validated pair, not statistical latency claims.

At the bottom of the loaded data, before → after:

- Live card trees: **1,200 → 36**.
- Attached DOM elements, including the surrounding application: **103,277 → 13,996**.
- JS heap after forced garbage collection: **729.7 → 114.4 MiB**, approximately **84% lower**.
- Total list height: **124,991 → 124,991 px**.

All five return positions in both variants restored card content with **0 px** visible-anchor drift and **0 px** total-height drift. Narrowing the window and restoring its original width preserved the original list height in both variants. There were no page exceptions. The baseline exposed an expandable metadata toggle and preserved its state; the final current run had no such toggle in its mounted initial window, so its interaction result is null rather than a claimed browser pass. Expanded metadata, focus, drag and context-menu retention are also covered by component regression tests.

Complete measurements are in `long-scroll-benchmark.json`.

## Results — timeline (view 2)

Recorded 7 December 2026 in headless Chromium 149.0.7827.55, 1440 × 900 viewport, the same real library (19,060 videos in this run's filter total), timeline layout and browser-only ascending ID sorting. One completed before/after pair (gate limited to view 1 → media on the regular path) loaded the same ordered 1,200 cards. View-1 numbers above do not prove this layout.

At the bottom of the loaded data, before → after:

- Live card trees: **1,200 → 17**.
- Attached DOM elements, including the surrounding application: **118,829 → 12,421**.
- JS heap after forced garbage collection: **648.9 → 98.9 MiB**, approximately **85% lower**.
- Total list height: **293,631 → 293,631 px**.

All five return positions in both variants restored card content with **0 px** visible-anchor drift and **0 px** total-height drift. Narrowing the window and restoring its original width preserved the original list height; expanded metadata stayed open across a distant scroll and return in both variants. There were no page exceptions.

The component tests cover the media-only gate (timeline/list enabled, tags disabled), disposal, shared observers, quick return before eviction, updated metadata on restoration, focus/drag/expanded-control retention, progressively stretched rows, width changes and grid-column changes at the same card width.

Complete measurements are in `long-scroll-benchmark-timeline.json`. Loaded records and 1,200 lightweight shells remain resident; GPU/image/native memory and production Electron process memory were not measured.
