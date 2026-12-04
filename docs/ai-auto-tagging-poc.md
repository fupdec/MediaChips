# Local AI auto tagging: experiment and integration notes

Date: 2026-12-04. Scope: an isolated image-tagging experiment. No application UI,
API, database schema, tag assignments, production dependencies or packaging changes.

## Current conclusion

JoyTag runs offline on the existing Node 22 / ONNX Runtime 1.14 stack on macOS
ARM64. Keep it as the first evaluation candidate, not an approved production model.
Quality approval requires a representative, manually reviewed sample, including
ordinary photographs, illustrations, adult content and video frames.

The installed Node binding has only the CPU backend registered. Explicit CoreML
selection fails with `no available backend found. ERR:`; Apple GPU acceleration
is **not** established by this experiment. Do not promise GPU support based on
CoreML availability in native ONNX Runtime.

## Repository mechanisms to reuse later

- `api/services/videoClipTagger.ts` already loads a local CLIP classifier and
  labels chapter frames through `labelFramesAtTimestamps`, with progress,
  cancellation checks and temporary-directory cleanup. This is zero-shot
  classification over a fixed prompt dictionary, not JoyTag multilabel inference.
- `api/services/clipEmbeddingModel.ts`, `embeddingModel.ts`, `faceOrtRuntime.ts`
  and `localAiAssist.ts` implement separate model lifecycles. The CLIP embedding
  service distinguishes writable model caches from bundled resources. Prefer a
  writable external cache for new models; do not copy their bundled-model fallback.
- `httpFileDownload.ts` provides atomic temporary-file downloads, redirects,
  timeouts, progress and retries. `downloadProgress.ts`, `modelDownloadStream.ts`
  and `manualModelImport.ts` supply progress streaming and manual installation.
  The HTTP downloader currently expects HTTP 200 and does not implement Range
  resume or pinned SHA-256 verification. Extend shared mechanisms in stage 2
  instead of creating a second download stack.
- `bulkJobs.ts` handles unique IDs, bounded batches, stop/resume and failed-item
  retries. `backgroundTasks.ts` exposes existing jobs via providers; it is a
  registry, not a queue. `concurrencyQueue.ts` and `packages/processing-core`
  already implement concurrency control. Choose an existing queue and register
  its job state rather than adding another scheduler.
- `api/utils/ffmpeg.ts::extractVideoFrame` writes frames atomically.
  `packages/frame-extraction` and `api/services/remoteProcessing` already cover
  extraction and managed remote-source processing. Respect their cancellation,
  authentication, source-version and temporary-file boundaries.
- Tags are stored in `api/db/schema/tags.ts`; active names have a global normalized
  unique index. Assignment identity is `(mediaId, tagId, metaId)` in
  `tagsInMedia.ts`. The repository's `bulkCreate` / `findOrCreate` assignments
  deduplicate and touch media update timestamps. Use these services rather than
  direct SQL writes. `shared/tagLookupName.ts` handles names and synonyms;
  `tagNameUniqueness.ts` handles conflicts. Model underscores, category selection,
  translations and ambiguous synonyms need an explicit mapping/review policy.
- Later writes must use existing change-history semantics and a transaction,
  preserve assignments by default, and revalidate library/source identity between
  preview and apply. No migration is needed for this experiment. Timestamped
  model evidence is a separate future schema decision.
- Enforce applicable Pro access on the server. Adult-model registration and
  capabilities must respect `shared/buildFlags.ts` and store/MAS restrictions;
  hiding tags in the renderer is insufficient. No existing gates are changed here.

The installed `onnxruntime-node` 1.14 implementation schedules synchronous native
`run()` calls with `process.nextTick`. Its handler disposal is a no-op and its
public session has no release method. An `await` does not protect the server's
event loop. Run inference in a separate worker/process; a process boundary also
provides reliable native-memory reclamation and cancellation by termination.
The PoC is therefore a standalone process and must not be imported into the app.

## Model and runtime checks

### JoyTag

The publisher provides ONNX weights and declares Apache-2.0 in the
[pinned model repository](https://huggingface.co/fancyfeast/joytag/tree/6b7f16331a6ccf0fdce37d5a9564715f6e772b22).
The graph is 366,116,154 bytes (349.16 MiB); the vocabulary adds 76,752 bytes.
The PoC pins revision `6b7f16331a6ccf0fdce37d5a9564715f6e772b22` and SHA-256
for **both** files and checks size and hash before loading native inference.

The verified graph has `input` shaped `[batch, 3, 448, 448]` and `output` shaped
`[batch, 5813]`. Its final node is `Gemm`, without a sigmoid. Apply sigmoid once
to the output logits. Graph interface and final operation were inspected locally.

The [publisher's reference implementation](https://github.com/fpgaminer/joytag)
uses white square padding, bicubic resizing and CLIP normalization. The PoC uses
existing `sharp` for RGB decoding, alpha flattening, EXIF orientation, square
padding, cubic resizing and NCHW float32 normalization. Sharp/libvips cubic is
not bit-exact Pillow bicubic; parity with the reference needs a tolerance test
on a fixed sample before quality results are treated as final. Alpha flattening
and EXIF orientation are explicit local decoding choices.

The vocabulary is Danbooru-oriented. Scores are independent model outputs, not
calibrated correctness probabilities. A 0.7 default can omit useful tags; retain
the requested default but compare thresholds on the same reviewed sample.

### WD Tagger v3

The [publisher's WD ViT v3 card](https://huggingface.co/SmilingWolf/wd-vit-tagger-v3)
declares Apache-2.0, supplies ONNX and explicitly requires ONNX Runtime >= 1.17.
The current 1.14 dependency cannot be assumed compatible. The repository lists
approximately 379 MB for ONNX. No weights were downloaded or benchmarked here.
This is the next comparison candidate, particularly for illustration-heavy data.

The [official inference code](https://huggingface.co/spaces/SmilingWolf/wd-tagger/blob/main/app.py)
uses BGR NHWC input and separate general, character and rating categories.
A JoyTag preprocessor must not be reused unchanged. Keep provider-specific
preprocessing, output interpretation and thresholds behind a future interface.

### JoyCaption

The [publisher's model card](https://huggingface.co/fancyfeast/llama-joycaption-beta-one-hf-llava)
describes an 8B BF16 captioning VLM. This is not a drop-in classifier with
per-tag confidence. A compatible export, runtime, resource budget and complete
commercial-license chain have not been verified here. The tested model repository
`LICENSE` URL returned 404; openness claims in prose alone do not establish terms.
Defer this candidate until classification quality demonstrates a need for captions.

### Licensing and platform boundaries

JoyTag and WD's published Apache-2.0 declarations make them candidates for
commercial use under that license's conditions; this is not a finding about
ownership of training images or an unconditional legal clearance. Preserve the
pinned license evidence and required notices before distribution. See the
[Apache-2.0 terms](https://www.apache.org/licenses/LICENSE-2.0).

[ONNX Runtime Node documentation](https://onnxruntime.ai/docs/get-started/with-javascript/node.html)
lists CPU prebuilds for macOS ARM64/x64, Windows and Linux. Only macOS ARM64 CPU
was actually executed here. Windows, Linux, Electron packaging and installer size
remain untested. The current app dependency is unchanged.

[Native CoreML provider documentation](https://onnxruntime.ai/docs/execution-providers/CoreML-ExecutionProvider.html)
does not establish support in the distributed Node package. A separately shipped,
signed native helper or custom Node runtime is a possible later experiment, not
a working GPU path. It would need profiling to distinguish CPU/GPU/ANE execution
and partial graph fallback; successful session creation alone is insufficient.

## Running the experiment

Use Node 22 with this repository's installed dependencies. No Python, model
repository code or new npm package is required by the PoC.

Download only the two pinned artifacts to an external directory. These are
explicit network operations; inference never downloads or uploads anything.
For example, on macOS/Linux with curl:

```sh
mkdir -p /tmp/mediachips-ai-tagging-poc/joytag
curl --fail --location --continue-at - --output /tmp/mediachips-ai-tagging-poc/joytag/model.onnx https://huggingface.co/fancyfeast/joytag/resolve/6b7f16331a6ccf0fdce37d5a9564715f6e772b22/model.onnx
curl --fail --location --continue-at - --output /tmp/mediachips-ai-tagging-poc/joytag/top_tags.txt https://huggingface.co/fancyfeast/joytag/resolve/6b7f16331a6ccf0fdce37d5a9564715f6e772b22/top_tags.txt
npx tsc -p tsconfig.scripts.json
node .scripts-build/ai-auto-tagging-poc.js --help
node .scripts-build/ai-auto-tagging-poc.js --model-dir /tmp/mediachips-ai-tagging-poc/joytag --threshold 0.7 --repeats 3 --threads 4 -- /absolute/path/to/images > /tmp/mediachips-ai-tagging-poc/results.jsonl
```

The directory is non-recursive; alternatively pass individual image paths after
`--`. Supported extensions: JPEG, PNG, WebP, BMP, TIFF, AVIF and HEIC, subject to
the installed sharp decoder's capabilities. Animated input uses its first frame.
Decoded images are capped at 40 megapixels. Process one image at a time; no
library pre-scan or decoded-image accumulation. Repeated/overlapping CLI inputs
are processed as supplied. Ctrl+C terminates this isolated process.

Output is JSONL with a `run` record, one `image` or `error` record per input and a
`summary`. Each image contains `{tag, score}` results, preprocessing and inference
times, current RSS and process peak RSS. The first inference is reported separately;
the warm mean covers all subsequent inferences. RSS includes native runtime,
model and decoder allocations, not just JavaScript heap. `elapsedMs` includes
hash verification, initialization, decoding and repeated inference. Per-image
failures continue and produce a nonzero exit; invalid/missing model artifacts fail
before inference. An empty directory also exits nonzero.

JSONL contains local paths and potentially sensitive predicted labels. Keep
user-specific results and review manifests outside Git and outside support logs.
The model is downloaded to `/tmp` for this experiment only and may be removed by
the OS; choose a persistent external directory for subsequent evaluations.

For an explicit unsupported-provider probe, with no CPU fallback configured:

```sh
node .scripts-build/ai-auto-tagging-poc.js --model-dir /tmp/mediachips-ai-tagging-poc/joytag --provider coreml -- /absolute/path/to/image.jpg
```

## Measurements and remaining acceptance

Initial technical smoke test: Apple M1 Pro, 32 GiB RAM, macOS ARM64, Node 22.22.0,
ORT 1.14.0, four inference threads, one image in flight. Two repository UI images,
four repeats each, default threshold 0.7: 2/2 succeeded, initialization 289 ms,
first inference 687 ms, subsequent mean 710 ms, process peak RSS 990 MiB.
These UI assets are not a quality benchmark.

A second technical run used the first eight JPEG paths sorted by filename in
`demo-data/files`, three repeats each at threshold 0.4. It completed 8/8 images,
first inference 600 ms, subsequent mean 743 ms and peak RSS 1,064 MiB. Repository
checks were running concurrently, so timings are illustrative, not isolated
performance claims. Manual inspection found a visible failure: the llama/alpaca
photograph `0376649e7136d9d6.jpg` received `horse` (0.588) and `sheep` (0.503).
This demonstrates why operational success does not establish acceptable quality.

The private library evaluation uses a bounded sample of existing thumbnails,
not original full-resolution images. Its results remain outside the repository.
Existing library tags are partial, potentially localized metadata, not exhaustive
ground truth. Do not report precision/recall from simple string overlap.

The supplied library contained 166,547 active image records. SQLite was opened
with `mode=ro` and `query_only=ON`; no migration, repair, tag update or application
startup was performed. Twenty-four image IDs were selected at evenly spaced
positions in ID order and their existing thumbnails were read. This is a
deterministic convenience sample, not a representative labeled benchmark.

That run completed 24/24 images with no errors, three inferences per image,
first inference 598 ms, warm mean 652 ms across 71 subsequent inferences, peak
process RSS 972 MiB and total elapsed time 47.6 seconds. The model/vocabulary
occupied 349.23 MiB on disk. Threshold 0.4 returned 25.42 tags/image on average
and no empty results; filtering the same predictions at 0.7 returned 6.54
tags/image and one empty result. These are output-volume measurements, **not
accuracy metrics**. No test/check workload was launched alongside this private run;
other desktop activity was not controlled.

Private outputs are under `/tmp/mediachips-ai-tagging-poc/`: `user-cpu.jsonl`
contains raw timings and predictions, `user-sample.json` records selection and
existing tags, `user-review.json` compares thresholds, `user-summary.json`
contains aggregate measurements, and `user-review.html` is a self-contained local
review document with thumbnails and existing/predicted tags. It has no network
resources or scripts and changes nothing in the application. These files may
contain adult content and must remain outside Git.

Before approving stage 2:

1. Review the private sample manually, then expand it across representative media
   types and content. Mark acceptable/rejected/missing labels at 0.4 and 0.7.
2. Repeat on originals and compare preprocessing with the publisher reference.
3. Compare WD on the same sample in an isolated newer-runtime environment; avoid
   upgrading the app's runtime without regression checks for CLIP and face models.
4. Measure warmed, uncontended runs and long-running memory behavior. A production
   system needs memory limits, cancellation and process teardown as well as speed.
5. Validate Windows/Linux and GPU separately. Video frame sampling/aggregation,
   existing-tag matching, review/apply, Model Manager and UI belong to stage 2.
