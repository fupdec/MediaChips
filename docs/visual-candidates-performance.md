# Cold visual duplicates: exact indexed candidates

## Change and equivalence

Cold searches now use an exact 64-bit Hamming index for normal grid, aligned-frame and thumbnail candidates. The existing worker, scope/cache isolation, invalidation, cancellation, queue limits, confidence rules and evidence comparator remain in place. No database migration, dependency, approximate nearest-neighbour search or persistent on-disk index is introduced.

For integer Hamming radius r, splitting 64 bits into r+1 disjoint bands guarantees that every matching hash shares at least one unchanged band. Buckets only propose candidates: an exact full 64-bit distance check rejects false positives. Radius zero uses two 32-bit bands for exact integer representation. Unequal-width bands cover all 64 bits, including bands crossing the 32-bit boundary.

The strong pass queries grids at the actual grid threshold and accumulates exact matches at aligned tile positions until the existing minimum can be satisfied. It no longer proposes nearly every pair just because two tiles share a four-bit nibble. The fast strong path requires valid normalized 16-character hashes, finite unique media IDs, positive minimum tile matches and grid/tile thresholds below 16. At tile distance below 16, every true matching tile also shared a nibble in the old implementation, so this preserves the old candidate semantics. Unusual thresholds, duplicate IDs or malformed hashes retain the historical strong-candidate path instead of silently changing its results.

The weak pass indexes valid frame and thumbnail samples separately. Existing BK trees are still built to assign insertion paths. Sorting indexed hits lexicographically by those paths reproduces the exact old DFS hit order without searching unrelated BK subtrees. Candidate-owner insertion order, weak-pair order, thumbnail side and first matching frame therefore stay unchanged. Weak edges still cannot join strong groups. Unsupported weak radii use the old BK query.

BK distance calculations cache each hash as two exact unsigned 32-bit words and use integer popcount instead of repeated BigInt bit-clearing loops. No 64-bit value is converted to one imprecise JavaScript Number.

The indexes are built per computation; their construction is included in the measurements. This is not a constant-time algorithm: dense matching buckets and the required pairwise evidence can still be quadratic. In particular, a common cover legitimately produces many separate possible-match pairs.

## Reproduce

```sh
node scripts/bench-visual-candidates.mjs --runs 3 --counts 500,1000
```

The benchmark never opens a user library or media file. It uses seeded in-memory fingerprints and temporary compiled worker files, removed after completion. The frozen pre-change source is `api/services/testFixtures/visualHashSimilarity.baseline.txt`; its SHA-256 is recorded with the samples. Both variants are transpiled identically. The production worker source is used with either kernel.

Timings are uninstrumented, with one excluded paired warm-up and three measured pairs, alternating before/after order. Every cold-worker sample starts a new worker and includes startup, input/output serialization and termination. Pure-function samples include parsing, index construction, clustering and evidence creation. Complete ordered outputs are compared outside the timed interval after every sample. Comparison counters are collected in separate instrumented runs; hash-distance checks count one full 64-bit comparison, and full-fingerprint comparisons count calls to the original semantic comparators.

## Recorded results: 7 December 2026

Node v22.22.0, seed 123456789, 64-bit grids, nine aligned frame hashes and one thumbnail per item. Random fixtures also contain explicit grid, tile, thumbnail and thumbnail/frame matches. Values below are medians of three runs.

- **500 files, cold worker: 2,107.1 → 92.0 ms (22.9×).** Pure clustering: 2,100.8 → 56.9 ms. Hash-distance checks: 2,867,690 → 268,068. Full-fingerprint comparisons: 124,745 → 5. All four output groups and their evidence/order match.
- **1,000 files, cold worker: 8,740.6 → 195.0 ms (44.8×).** Pure clustering: 8,664.6 → 150.9 ms. Hash-distance checks: 11,251,472 → 1,036,907. Full-fingerprint comparisons: 499,453 → 6. All five output groups and their evidence/order match.
- **150 files in dense groups with a shared cover, cold worker: 262.1 → 168.2 ms (1.6×).** Pure clustering: 209.2 → 114.2 ms. Hash-distance checks: 233,808 → 133,384. Full-fingerprint comparisons: 23,025 → 11,850. All 10,515 output groups and their evidence/order match. This case illustrates the unavoidable cost of large output and evidence construction.

Full samples are in `visual-candidates-benchmark.json`. These are synthetic kernel/cold-worker measurements, not HTTP endpoint latency, user-library search time or UI responsiveness. SQLite reads, cache hits, media I/O and application startup are excluded. Real-library fingerprints and production Electron UI were not benchmarked here.

## Regression coverage

The frozen original implementation is evaluated independently in parity tests. Complete strong groups and complete strong/possible outputs are compared across seeded mixed fixtures, shuffled row order, dense shared covers, distance boundaries, fractional thresholds, thresholds outside the fast path, malformed/short/long/uppercase hashes, thumbnail-only records, duplicate IDs and non-finite IDs. Separate exhaustive index tests check every supported radius against brute-force 64-bit bit counts, including the 32-bit boundaries. Real-worker tests compile the new helper into their isolated temporary tree and verify the existing lifecycle and queued-request behaviour.
