# Incremental AI-index status

## Behaviour

Status retains numeric preview inventories and one readiness flag per contributing media ID, not embedding vectors or media records. A separate connection-local TEMP journal records media/embedding insertion, deletion, ID/type changes and embedding model/dimension/byte changes. Ordinary annotation edits do not invalidate counts. Changed IDs are loaded in bounded SQL chunks; their previous contribution is replaced rather than counting the entire library again.

All three managed preview directories are checked using device/inode and nanosecond mtime/ctime. Unchanged directories are not enumerated. When one changes, only that directory is listed and the filename difference contributes affected IDs. Creating/deleting previews, adding a nine-frame grid and falling back to a thumbnail therefore update the same counts as the previous scanner. This is incremental counting with cached directory inventories, not a filesystem watcher: a changed folder still requires enumeration.

The original counting semantics are retained, including canonical filename checks, numeric alias/uppercase names, wrong-folder candidates, grid priority, packed-vector lengths, model selection and inclusion of trashed media. Model-loading state is read separately on every status request.

`fresh: true` and a five-minute on-read reconciliation rebuild inventories and counts. External SQLite commits, main-schema/type changes, missing TEMP tracking and journal pruning trigger a full database reconciliation. The main library schema is unchanged; no migration or persistent metadata is added. Transactions use uncached counts and do not consume the committed journal. Concurrent requests serialize; failed refreshes are not reused. Stable application proxies are pinned to the actual connection, and library restoration invalidates pending/cached work under the existing operation lease.

Directory stamps and database revisions are checked after asynchronous work. If they change, the operation retries up to three times; continuously changing inputs return the existing `409 library_changed` error instead of publishing an inconsistent count. Periodic/forced reconciliation also provides a fallback for filesystems whose change timestamps are insufficient. Inventories and readiness flags use O(n) memory; there are no new watchers, open directory handles or background timers.

## Reproduce

```sh
node scripts/bench-clip-status.mjs --runs 5 --counts 10000,50000
```

The script uses separate in-memory SQLite connections and temporary empty JPG previews. It never opens a user library, media originals or models. Fixtures contain equal image/video counts, thumbnail previews, grids for a quarter of the items, and initially missing embeddings for a third. Three-dimensional zero vectors exercise byte-length counting without inference.

The original full scanner is frozen in `api/services/testFixtures/clipBackfillCounts.baseline.txt`. Its checksum and complete samples are in `clip-status-benchmark.json`. Transpilation, file creation and database seeding are excluded. Each case alternates execution order, excludes one paired warm-up, measures five pairs and checks exact `{total, hashed, pending}` equality. Embedding cases include the writes and trigger overhead. Preview mutation occurs before both measurements. I/O counters are measured separately.

The baseline full scan represents the old status-cache miss after an application embedding write, not an old cache hit. Cold here means empty counter state with warm OS/SQLite caches and TEMP tracking. HTTP, model readiness and inference are excluded.

## Recorded results: 7 December 2026

Node v22.22.0. Medians of five runs, before → after:

- **50,000 items, one embedding update: 88.36 → 0.264 ms (335×).** Preview directory listings: **3 → 0**; media rows read: **50,000 → 1**.
- **50,000 items, 100 embedding updates: 95.67 → 2.98 ms (32×).**
- **50,000 items, one grid added/removed: 97.84 → 12.76 ms (7.7×).** Only the changed directory is enumerated.
- **10,000 items, one embedding update: 21.45 → 0.637 ms (34×).** Directory listings: **3 → 0**; rows read: **10,000 → 1**.
- **Initial full counts remain necessary:** 50,000 items **88.61 → 96.94 ms**; 10,000 items **28.73 → 32.09 ms**. The initial pass is slightly slower because it builds retained inventories and contributions. These results do not claim faster cold initialization or faster old-cache hits.

These are synthetic status-counter timings, not end-to-end UI or real-library measurements. The useful improvement is avoiding repeated full scans during indexing while keeping counts current after individual changes.

## Regression coverage

Tests compare counts with the frozen scanner after embedding writes/deletions/model/dimension changes, ID moves, pending-media insertion/deletion, implicit REPLACE deletion, type changes, preview/grid additions/removals, alias filenames, orphan previews and trash edits. They also exercise transaction rollback/commit, external connections, schema changes, missing TEMP triggers, model/path isolation, explicit/periodic refresh, concurrent callers, invalidation, independent journal consumers, writes during scans and failed/changing directory reads. Integration coverage verifies the live model status and the existing CLIP worker/cache behaviour.

Validation completed before the request to stop further test runs: API types and lint passed; the two targeted files passed all 16 tests. The broader `npm run check` passed 2,137 tests but failed one pre-existing visual-duplicate parity test on its 5-second timeout. That broad run is not reported as passing; no further tests were launched.
