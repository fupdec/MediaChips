# Visual duplicate cache and worker

Visual duplicate clustering runs in one persistent worker thread. The strong/possible evidence rules are unchanged. Cold candidate selection was subsequently accelerated with exact Hamming-band indexes; see `visual-candidates-performance.md` for the algorithm, parity checks and before/after measurements. This applies to the visual duplicate filter, the duplicate-groups endpoint, single-card lookups and selected-card lookups. Exact and scene duplicate behaviour is unchanged; the group service returns a promise.

## Cache and invalidation

- Results and in-flight work are shared only for the same actual SQLite connection, media type, normalized candidate-ID set and similarity thresholds. A filtered scope is clustered independently, never obtained by trimming library-wide clusters: that would allow out-of-scope cards to bridge groups.
- The application exposes a stable SQLite proxy. Cache identity resolves that proxy to the real connection, so switching or reopening a library cannot reuse another connection's results.
- TEMP triggers increment a connection-local revision on media insert/delete, changes to IDs, fingerprints, media type or trash state, and changes to media-type membership/type. They do not change the persisted library schema and need no Drizzle migration. Main-schema version changes reinstall missing TEMP triggers.
- `PRAGMA data_version` invalidates results after another connection commits. This is deliberately conservative for external writers. Ordinary unrelated writes on the active connection leave the cache warm.
- Transaction-local results are never retained. This also avoids retaining a snapshot that was rolled back, including a first lookup inside a transaction.
- Existing media-cache invalidation and library-restore hooks clear results and terminate obsolete work. A new request that observes a changed revision cancels pending work for the old revision. A computation that finishes after a library or revision change returns `409 library_changed`, rather than publishing stale groups.
- Each connection retains up to eight scopes, with a combined weight budget of 100,000 input rows plus output IDs/evidence records. Oversized outputs can be returned but are not retained. Callers receive independent clones and cannot mutate cached groups.

## Worker lifecycle

The worker receives only fingerprint rows and similarity options. It never opens a database or accesses media files. One computation runs at a time, with at most eight waiting jobs and a five-minute active-job timeout. Overflow returns 503. Crashes, unexpected clean exits, cancellation and timeouts reject the affected request; subsequent work can start a fresh worker. There is no main-thread clustering fallback.

Concurrent identical requests share a job. Cancelling one subscriber leaves the job running for other subscribers; cancelling the last one stops it. HTTP disconnect signals reach both the duplicate-groups endpoint and the list/filter paths. Work uses the existing library-operation leases and foreground duplicate-search lifecycle, including restore cancellation.

The emitted worker lives at `api/workers/visualDuplicatesWorker.js` relative to the compiled backend. The existing unified backend compiler includes it; no new runtime dependency or special packaging copy step is needed. Tests compile a minimal worker fixture into a temporary directory to exercise actual worker threads on a clean checkout.

## Reproduce the comparison

Run sequentially, without concurrent unit tests or other CPU-heavy tasks:

```sh
node scripts/compile.mjs backend
node scripts/bench-visual-duplicates.mjs --count 500 --runs 3
```

The script creates a temporary SQLite file and deterministic random 64-bit fingerprints, nine frame hashes and a thumbnail per item. It includes strong and weak matching fixtures, checks exact output equality before/after offloading and after fingerprint invalidation, and removes the temporary library. It never opens a user library.

## Recorded result: 6 December 2026

Source: `docs/visual-duplicates-benchmark.json`, Node v22.22.0, 500 fingerprints, seed 123456789. Times are medians of three sequential runs unless noted. Baseline includes loading the fingerprint rows; cold-worker runs include loading, worker startup, message transport and result cloning.

- Before, synchronous clustering: **2345.16 ms**. Per-run maximum event-loop timer lag: **2159.25–2385.54 ms**.
- After, cold cache and a new worker: **2260.48 ms**. Per-run maximum timer lag: **0.76–27.30 ms**.
- After, warm cache: **0.21 ms**. The fingerprint rows are not reloaded or clustered.
- After editing a fingerprint, first request only: **2249.28 ms**, maximum timer lag **0.88 ms**. The result matched synchronous recomputation of the changed rows.

The cold computation is essentially unchanged; the small time difference is not evidence of a faster clustering algorithm. The measured improvements are avoiding repeat computation and keeping the backend event loop responsive while a cold search runs. Timer lag is measured with a 5 ms heartbeat, including a short drain after completion; it is not an HTTP latency measurement or browser frame-time measurement. Random hashes are a reproducible stress case, not a model of a particular user's library. Real-library, UI, import and playback performance were not measured.

## Regression coverage

Tests cover strong/possible evidence parity in real threads; concurrent jobs; cancellation; queue bounds; timeout/crash recovery; private result copies; scoped and per-connection caching; fingerprint, membership and external-connection invalidation; rollback; first lookup in a transaction; stale in-flight work; stable proxies; and awaiting asynchronous group results in the controller. Existing scoped duplicate, thumbnail backfill and exact/scene duplicate tests were adapted to the promise-returning service.
