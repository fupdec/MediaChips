# Viewport-first regular card grids

## Rendering policy

Cards with metadata, lists and timelines use ordinary DOM layout and progressive mounting. They no longer enter the measured-height virtual grid. Masonry, squares and grouped views keep their existing regular paths. Fixed-height minimal cards and chip views may use virtualization automatically from 1,000 filtered items. Folder grids keep their existing fixed-height virtualization.

The virtualization Appearance control, settings-search entry and obsolete locale labels have been removed. Old settings-section links resolve to Appearance → Cards. Stored `virtualImageGrid` values remain in the compatibility settings shape but are not consulted by the card layout; there is no hidden On/Off override.

## Current-screen work first

The initial media-card render budget is derived from available width, viewport height and the existing card-stride estimate, with one spare row and a maximum of 48 cards. A window-sized fallback is available before the first ResizeObserver measurement. Once width is known, the budget is refined without unmounting already displayed cards. This avoids increasing the initial mount count inside the first observer delivery and generating a ResizeObserver loop warning.

After the first screen, the remaining loaded cards mount three at a time between paint opportunities. Standard media cards (view 1) now retain lightweight measured shells and release distant component trees; see `long-scroll-performance.md`. Other regular layouts still retain their mounted cards, including tag pages. There is no estimated head spacer in regular grids. Infinite scrolling still fetches pages incrementally; the loaded data and retained layout shells can grow during a long session, so this is not an indefinitely bounded DOM or memory claim.

No new prefix-sum/Fenwick index was added to the variable-height virtual path: that earlier optimization plan was superseded by removing that rendering path for natural-height card views. Thumbnail requests, lazy-preview visibility and backend list queries are unchanged.

## Browser comparison

```sh
node scripts/bench-natural-grid.mjs
```

Recorded 6 December 2026 in Chromium 149.0.7827.55. The fixture uses the actual Vue virtual-grid, responsive-grid and progressive-render composables with synthetic card DOM, local SVG posters, a 1100 px content width, a 720 px scroll viewport, 96 loaded cards and a 24-card append. It does not load Item.vue, the full application, a user library or backend APIs. The pre-change virtual composable comes from git commit `fc0871c92aafb0a65bf28f2c5dddab1619e68b1f`.

The three cases run five measured repetitions after one warm-up each. Initial-viewport readiness checks actual visibility (excluding the pre-measurement hidden grid), complete rows intersecting the viewport, vertical coverage and ready poster images. A following animation frame gives the browser a paint opportunity. Times are fixture readiness measurements, not compositor/FPS measurements or an end-to-end media-loading benchmark.

- virtual-before: median first visible card **21.0 ms**, complete viewport **21.2 ms**; mounted at readiness **[32]**, visible **[12]**; anchor drift after above-viewport height growth **[225] px**; ResizeObserver warnings **[0]**.
- regular-three: median first visible card **15.3 ms**, complete viewport **32.1 ms**; mounted at readiness **[12]**, visible **[12]**; anchor drift after above-viewport height growth **[0] px**; ResizeObserver warnings **[0]**.
- after: median first visible card **17.8 ms**, complete viewport **17.9 ms**; mounted at readiness **[19]**, visible **[12]**; anchor drift after above-viewport height growth **[0] px**; ResizeObserver warnings **[0]**.

Both ordinary-grid cases preserved their scroll anchor after changing a card above the viewport; the virtual baseline shifted the observed anchor by 225 px in this fixture. Every case retained the first DOM card across append. The final regular case had no page exceptions or ResizeObserver loop warnings. Raw samples are in `docs/natural-grid-benchmark.json`.

The reduction in mounted cards is the useful result for the current viewport. The small absolute time differences depend on frame phase and synthetic card cost and should not be read as a guaranteed real-library speedup. Real Item.vue previews, metadata, network/storage delays and long-session memory were not profiled.

## Regression coverage

Unit tests cover natural-height rejection even under forced virtual mode, fixed-height eligibility and the automatic threshold, viewport render budgets and their cap, preserving mounted cards when the budget shrinks or data append, resetting after a filter/sort replacement, and disposal of queued batches. Settings tests cover removal from search, legacy link routing and locale-key consistency. Browser assertions cover append identity and nearby scrolling while heights change above the viewport; distant scrollbar jumps are deliberately not the performance target.
