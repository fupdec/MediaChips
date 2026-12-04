/** Offline experiment only. Compile with tsconfig.scripts.json; run in a separate process. */
import {createHash} from 'node:crypto'
import {createReadStream} from 'node:fs'
import {opendir, readFile, stat} from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import {performance} from 'node:perf_hooks'
import {once} from 'node:events'
import sharp from 'sharp'
import * as ort from 'onnxruntime-node'

export const JOYTAG = {
  repository: 'fancyfeast/joytag',
  revision: '6b7f16331a6ccf0fdce37d5a9564715f6e772b22',
  license: 'Apache-2.0 (declared by publisher)',
  size: 448,
  tagCount: 5813,
  files: [
    {name: 'model.onnx', bytes: 366116154, sha256: 'f85b7130e6e549b5b0822537007b7482e8c4c8e754c8d9a5bee08e27050e1097'},
    {name: 'top_tags.txt', bytes: 76752, sha256: '32b1963a234af848643b2bbf47d8eff1f1c7889406810c57b980f41b2b9e01d0'},
  ],
} as const

type Options = {
  modelDir: string
  threshold: number
  repeats: number
  threads: number
  provider: 'cpu' | 'coreml'
  inputs: string[]
  help: boolean
}

export function parseOptions(args: string[]): Options {
  const result: Options = {modelDir: '', threshold: 0.7, repeats: 3, threads: 4, provider: 'cpu', inputs: [], help: false}
  for (let i = 0; i < args.length; i++) {
    const arg = args[i]
    if (arg === '--') {
      result.inputs.push(...args.slice(i + 1))
      break
    }
    if (arg === '--help') result.help = true
    else if (arg.startsWith('--')) {
      if (!['--model-dir', '--threshold', '--repeats', '--threads', '--provider'].includes(arg)) throw new Error(`Unknown option: ${arg}`)
      const value = args[++i]
      if (!value || value.startsWith('--')) throw new Error(`Missing value for ${arg}`)
      if (arg === '--model-dir') result.modelDir = value
      if (arg === '--threshold') result.threshold = Number(value)
      if (arg === '--repeats') result.repeats = Number(value)
      if (arg === '--threads') result.threads = Number(value)
      if (arg === '--provider') {
        if (value !== 'cpu' && value !== 'coreml') throw new Error('Provider must be cpu or coreml')
        result.provider = value
      }
    } else result.inputs.push(arg)
  }
  if (!Number.isFinite(result.threshold) || result.threshold < 0 || result.threshold > 1) throw new Error('Threshold must be between 0 and 1')
  if (!Number.isInteger(result.repeats) || result.repeats < 1 || result.repeats > 100) throw new Error('Repeats must be an integer between 1 and 100')
  if (!Number.isInteger(result.threads) || result.threads < 1 || result.threads > 32) throw new Error('Threads must be an integer between 1 and 32')
  if (!result.help && (!result.modelDir || !result.inputs.length)) throw new Error('Supply --model-dir and at least one image or directory (see --help)')
  return result
}

export async function verifyFile(filePath: string, expected: {bytes: number; sha256: string}): Promise<void> {
  if ((await stat(filePath)).size !== expected.bytes) throw new Error(`Unexpected file size: ${path.basename(filePath)}`)
  const hash = createHash('sha256')
  for await (const chunk of createReadStream(filePath)) hash.update(chunk)
  if (hash.digest('hex') !== expected.sha256) throw new Error(`SHA-256 mismatch: ${path.basename(filePath)}`)
}

export function parseTags(text: string): string[] {
  const tags = text.split(/\r?\n/).map(tag => tag.trim()).filter(Boolean)
  if (tags.length !== JOYTAG.tagCount || new Set(tags).size !== tags.length) throw new Error('Unexpected JoyTag vocabulary')
  return tags
}

export function normalizeRgb(rgb: Uint8Array, pixels: number): Float32Array {
  if (rgb.length !== pixels * 3) throw new Error('Expected RGB pixels')
  const mean = [0.48145466, 0.4578275, 0.40821073]
  const std = [0.26862954, 0.26130258, 0.27577711]
  const result = new Float32Array(pixels * 3)
  for (let i = 0; i < pixels; i++) {
    for (let channel = 0; channel < 3; channel++) {
      result[channel * pixels + i] = (rgb[i * 3 + channel] / 255 - mean[channel]) / std[channel]
    }
  }
  return result
}

export async function prepareImage(filePath: string): Promise<Float32Array> {
  // Decode one image at a time; reject decompression bombs and never modify the source.
  const {data, info} = await sharp(filePath, {limitInputPixels: 40_000_000, animated: false})
    .autoOrient().flatten({background: 'white'}).toColourspace('srgb').removeAlpha()
    .raw().toBuffer({resolveWithObject: true})
  const side = Math.max(info.width, info.height)
  const left = Math.floor((side - info.width) / 2)
  const top = Math.floor((side - info.height) / 2)
  // Materialize the padding first: sharp otherwise applies resize before extend.
  const padded = await sharp(data, {raw: {width: info.width, height: info.height, channels: 3}})
    .extend({left, top, right: side - info.width - left, bottom: side - info.height - top, background: 'white'})
    .raw().toBuffer()
  const rgb = await sharp(padded, {raw: {width: side, height: side, channels: 3}})
    .resize(JOYTAG.size, JOYTAG.size, {kernel: sharp.kernel.cubic}).raw().toBuffer()
  return normalizeRgb(rgb, JOYTAG.size * JOYTAG.size)
}

export function selectTags(logits: ArrayLike<number>, tags: string[], threshold: number) {
  if (logits.length !== tags.length) throw new Error('Output length does not match vocabulary')
  const results: {tag: string; score: number}[] = []
  for (let i = 0; i < tags.length; i++) {
    const logit = logits[i]
    if (!Number.isFinite(logit)) throw new Error('Non-finite model output')
    const score = 1 / (1 + Math.exp(-logit))
    if (score >= threshold) results.push({tag: tags[i], score})
  }
  return results.sort((a, b) => b.score - a.score || a.tag.localeCompare(b.tag))
}

const IMAGE_EXTENSION = /\.(jpe?g|png|webp|bmp|tiff?|avif|heic)$/i

export async function* iterateImages(inputs: string[]): AsyncGenerator<string> {
  // No recursive pre-scan, symlink following or array of decoded library images.
  for (const input of inputs) {
    const absolute = path.resolve(input)
    const info = await stat(absolute)
    if (info.isFile()) {
      if (!IMAGE_EXTENSION.test(absolute)) throw new Error(`Unsupported image extension: ${absolute}`)
      yield absolute
    } else if (info.isDirectory()) {
      const directory = await opendir(absolute)
      for await (const entry of directory) {
        if (entry.isFile() && IMAGE_EXTENSION.test(entry.name)) yield path.join(absolute, entry.name)
      }
    } else throw new Error(`Not an image or directory: ${absolute}`)
  }
}

async function emit(value: unknown): Promise<void> {
  if (!process.stdout.write(`${JSON.stringify(value)}\n`)) await once(process.stdout, 'drain')
}

export async function main(args: string[]): Promise<void> {
  const options = parseOptions(args)
  if (options.help) {
    console.log(`Offline JoyTag PoC (no database or network access).
Usage: node .scripts-build/ai-auto-tagging-poc.js --model-dir /external/joytag [options] -- image.jpg /images
Options: --threshold 0.7 --repeats 3 --threads 4 --provider cpu|coreml
Directories are non-recursive. Output is JSONL: run, image/error, summary.
First inference is cold; subsequent repeats are warm. Scores are not calibrated probabilities.
CoreML is an explicit compatibility probe, without CPU fallback. Ctrl+C stops the process.`)
    return
  }
  sharp.cache(false)
  sharp.concurrency(1)
  const started = performance.now()
  for (const file of JOYTAG.files) await verifyFile(path.join(options.modelDir, file.name), file)
  const tags = parseTags(await readFile(path.join(options.modelDir, 'top_tags.txt'), 'utf8'))
  const verifiedMs = performance.now() - started
  const baselineRssBytes = process.memoryUsage().rss
  const loadStarted = performance.now()
  // The installed ORT 1.14 binding runs synchronously. This CLI must stay outside Electron/server.
  const session = await ort.InferenceSession.create(path.join(options.modelDir, 'model.onnx'), {
    executionProviders: [options.provider],
    intraOpNumThreads: options.threads,
    interOpNumThreads: 1,
  })
  try {
    if (session.inputNames.length !== 1 || session.outputNames.length !== 1) throw new Error('Unexpected JoyTag graph interface')
    await emit({type: 'run', model: JOYTAG, platform: process.platform, arch: process.arch,
      cpu: os.cpus()[0]?.model, totalMemoryBytes: os.totalmem(), node: process.version,
      runtime: require('onnxruntime-node/package.json').version, providerRequested: options.provider,
      threshold: options.threshold, repeats: options.repeats, threads: options.threads,
      verificationMs: verifiedMs, initializationMs: performance.now() - loadStarted,
      baselineRssBytes, loadedRssBytes: process.memoryUsage().rss,
      inputNames: session.inputNames, outputNames: session.outputNames,
      preprocessing: 'RGB, white square padding, cubic resize, CLIP normalization, NCHW; sharp is not bit-exact Pillow',
      scoreMeaning: 'sigmoid(logit), not a calibrated probability'})
    let succeeded = 0
    let failed = 0
    let warmRuns = 0
    let warmTotalMs = 0
    let firstInferenceMs: number | null = null
    for await (const file of iterateImages(options.inputs)) {
      try {
        const imageStarted = performance.now()
        const input = new ort.Tensor('float32', await prepareImage(file), [1, 3, JOYTAG.size, JOYTAG.size])
        const preprocessingMs = performance.now() - imageStarted
        const inferenceMs: number[] = []
        let predictions: ReturnType<typeof selectTags> = []
        for (let i = 0; i < options.repeats; i++) {
          const inferenceStarted = performance.now()
          const output = (await session.run({[session.inputNames[0]]: input}))[session.outputNames[0]]
          const elapsed = performance.now() - inferenceStarted
          inferenceMs.push(elapsed)
          if (firstInferenceMs === null) firstInferenceMs = elapsed
          else { warmTotalMs += elapsed; warmRuns++ }
          if (output.type !== 'float32' || output.dims.length !== 2 || output.dims[0] !== 1 || output.dims[1] !== tags.length) throw new Error('Unexpected JoyTag output tensor')
          predictions = selectTags(output.data as Float32Array, tags, options.threshold)
        }
        succeeded++
        await emit({type: 'image', file, preprocessingMs, inferenceMs, tags: predictions,
          rssBytes: process.memoryUsage().rss, peakRssBytes: process.resourceUsage().maxRSS * 1024})
      } catch (error) {
        failed++
        await emit({type: 'error', file, message: error instanceof Error ? error.message : String(error)})
      }
    }
    await emit({type: 'summary', succeeded, failed, firstInferenceMs, warmRuns,
      warmMeanInferenceMs: warmRuns ? warmTotalMs / warmRuns : null,
      peakRssBytes: process.resourceUsage().maxRSS * 1024, elapsedMs: performance.now() - started})
    if (failed || !succeeded) process.exitCode = 1
  } finally {
    // ORT 1.14 has no public release API; process exit is the native-memory boundary.
    await (session as ort.InferenceSession & {release?: () => Promise<void>}).release?.()
  }
}

if (require.main === module) {
  main(process.argv.slice(2)).catch(async error => {
    await emit({type: 'fatal', message: error instanceof Error ? error.message : String(error)})
    process.exitCode = 1
  })
}
