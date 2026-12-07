# Migration assessment — Rust / Tauri vs staying on Node / Electron

## Decision frame

| Criterion | Stay on master | Adopt Rust backend + Tauri |
|-----------|----------------|----------------------------|
| Time to production | **Low** — shipping path today | **High** — experimental branch, manual porting |
| Performance (proven this audit) | Competitive on aggregates; higher RSS | Faster micro-endpoints; **slower** on some aggregates until SQL ported |
| Feature completeness | **Full** plugins + mpv | **Partial** plugins; player/shell gaps |
| Team skills | TypeScript/Vue/Electron | + Rust, Axum, Tauri release |
| GPL / packaging | Established `release/` Electron | Rust artifacts coexist (`release/mac-arm64-rust/`) |

## When Rust migration is justified

- Product goal is **smaller memory footprint** on backend-only deployments (Docker/NAS) **and** team can maintain `mc-backend` parity.
- Desktop packaging should shed **Electron + Chromium** weight — Tauri WebView is acceptable without mpv-level player features.
- Official importers (Jellyfin/Stash/…) suffice; **third-party Node plugins are not required**.

## When to stay on Node/Electron

- **Node plugins** (adult zip `mainEntry`, community extensions) are essential.
- **Native mpv** playback and mature Electron integrations (tray, multi-window, auto-update) are non-negotiable.
- Recent master **SQL/filter/index** work (`d146a999`, visual Hamming, CLIP) must ship on one codebase without dual maintenance.

## Cost of dual stacks (current model)

`docs/rust-backend.md` requires **hand port** of every `api/` change. Post-3.3.0 table shows **~15+ backend optimizations** still Pending on Rust — dual maintenance tax is **active**.

## Risk register (Rust path)

| Risk | Severity |
|------|----------|
| Parity drift | High |
| Filter/visual work blocks Tokio without worker | Medium |
| Plugin ecosystem break | High |
| Player regression vs mpv | Medium |
| macOS/Windows signing for new binary | Medium |

## Risk register (stay on Node)

| Risk | Severity |
|------|----------|
| RAM on low-end devices | Medium |
| Event-loop latency spikes | Medium |
| Electron CVE / upgrade churn | Low–medium |

## Recommended strategy (audit opinion)

1. **Default:** Continue **Electron + Node** as production; invest per [OPTIMIZATION_ROADMAP.md](./OPTIMIZATION_ROADMAP.md).
2. **Rust branch:** Treat as **parity chase + optional Tauri distro**, not performance proof until Pending SQL/index/items are closed **and** benchmarks repeat on **realistic** libraries (tags, meta, FTS, CLIP).
3. **Re-evaluate migration** when: (a) Rust `docs/rust-backend.md` Pending table empty for perf commits, (b) plugin story defined, (c) desktop bench parity within 10% cold start **including** shell.

## Side-by-side operation (today)

- Ports: Node 12321, Rust 12322 (defaults).
- Profiles: `MediaChips` vs `MediaChipsRust`.
- Compare fairly: same `db.sqlite` copy, release `mc-backend`, see [BENCHMARKS.md](./BENCHMARKS.md).

## Unverified hypotheses

- Rust will beat Node on **full** CLIP/visual workloads after porting **all** indexes (not proven).
- Tauri cold start always beats Electron (not measured here).
- `1M` row libraries expose different bottlenecks (likely SQL + index maintenance; not run).