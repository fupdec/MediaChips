# Similarity grouping: indexed exact candidates

## Behaviour and scope

The shared grouping kernel now indexes exact-copy candidates by raw filesize and oshash, with separate pools for compatible media types. A missing media type remains a wildcard, as in the previous comparison rules. Hashes are not case-normalized and null/undefined filesize values remain distinct.

The original-priority comparator is unchanged: quality, largest, smallest, oldest and newest retain the existing filesize and ID tie-breakers. Originals are still processed in the same sorted order. Candidate pools are merged in the original pending-map insertion order, without sorting a dense visual pool on every step. Overlapping exact/grid/frame candidates are emitted once. Every match still goes through the unchanged couldMatch and compareSimilarity logic against its selected original; no transitive A–B–C grouping is introduced.

Consumed cards are removed from every index. Duplicate input IDs retain the previous pending-map semantics. Both synchronous and cooperative asynchronous APIs use the same generator, preserving progress and cancellation behaviour. No API, database migration, dependency, Rust module or 5000-card service limit is added or changed. The single-target lookup service is unchanged.

For valid database media-type IDs, the exact-only pass visits compatible fingerprint buckets rather than all remaining cards: index construction is O(n), with the existing O(n log n) original-priority sort. Index storage is O(n). Same-size cards with different or missing fingerprints do not create pair comparisons. Dense visual pools can still require O(v²) comparisons; this change is not an approximate visual-similarity index.

## Reproduce

```sh
node scripts/bench-similarity-grouping.mjs --runs 5
```

The script requires the repository history and installed development dependencies. It reads the pre-change source from immutable git commit `9378d2a5aadd371b7367785fda70b09c5b7d2762` and the current source from disk. That commit was verified to match the local file before editing. Both versions are transpiled identically and executed in an ordinary Node context. No isolated VM context is used, because it changes builtin costs.

Only synthetic in-memory cards are generated; no database or user media is opened. Each case has one untimed parity/warmup pass followed by five timed runs, alternating the order of old and new implementations. Timings include index construction, original sorting, grouping and evidence creation, but exclude input allocation and output assertions. Complete group objects, original/member order and evidence are compared; asynchronous results are checked too.

## Recorded comparison: 6 December 2026

Node v22.22.0; deterministic seed 123456789; default duplicate policy with visual version search enabled. Values below are medians of five runs. Full samples and policy are in `docs/similarity-grouping-benchmark.json`.

- unique sizes and fingerprints, 1000 cards (0 groups): **9.589 → 1.213 ms**, 7.91×.
- unique sizes and fingerprints, 2500 cards (0 groups): **42.623 → 2.068 ms**, 20.61×.
- unique sizes and fingerprints, 5000 cards (0 groups): **171.890 → 5.374 ms**, 31.99×.
- same size, unique fingerprints, 5000 cards (0 groups): **143.647 → 6.515 ms**, 22.05×.
- exact copies in groups of five, 5000 cards (1000 groups): **53.239 → 10.258 ms**, 5.19×.
- missing fingerprints, same size, 5000 cards (0 groups): **88.213 → 2.919 ms**, 30.22×.
- sparse visual pool (1% of items), 5000 cards (0 groups): **212.812 → 11.045 ms**, 19.27×.
- dense visual pool (all items), 300 cards (0 groups): **96.083 → 101.430 ms**, 0.95×.
- one fingerprint across five known media types, 5000 cards (5 groups): **17.117 → 8.790 ms**, 1.95×.

The exact-candidate cases improve substantially, including when visual search is enabled but few cards have previews. The dense 300-card visual case is about 6% slower in this run: visual comparisons remain quadratic and the candidate index has overhead. These are local pure-function measurements, not HTTP latency, real-library import speed, UI frame time or a Rust comparison.

## Regression coverage

The colocated tests retain a frozen full-scan reference implementation and compare complete results for all five original priorities, all three visual strictness settings, visual search on/off, shuffled seeded mixed libraries, nullable media types, missing/invalid fingerprints, raw filesize edge cases and duplicate input IDs. Existing no-chaining, async progress and cancellation tests remain. Backend similarity tests exercise the same shared kernel through the current database service.
