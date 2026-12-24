import fs from 'fs'
import path from 'path'
import {once} from 'events'
import {randomUUID} from 'crypto'
import {spawn, type ChildProcess} from 'child_process'
import type {Writable} from 'stream'
import type {ApiDb} from '../types/db'
import {assertLibraryOperationAllowed, runLibraryOperation} from './libraryMaintenance'
import {ffprobe, resolveFfprobeDuration, resolveConversionVideoEncoder} from '../utils/ffmpeg'
import {getFfmpegPath} from '../utils/ffmpegPaths'
import {findPrimaryVideoStream, getVideoStreamDimensions} from '../utils/ffprobeMath'
import {runWithConversionLimit} from './mediaPostProcessQueue'
import {flushDirectory, flushFile} from '../utils/durableWrite'
import {createMediaRepository} from '../db/repositories/media'
import {runMediaBulkLiteImport} from './mediaBulkLiteImport'
import {isVirtualZipPath} from './zipGallery'
import {registerBackgroundTaskProvider, type BackgroundTaskProviderItem} from './backgroundTasks'
import {readRawFrames} from '../utils/rawFrameStream'
import {ensureRealesrganEngine, hasRealesrganModel, type RealesrganEngine} from './realesrganEngine'
import {getModelsRoot} from './tagImageAiUpscale'
import {
  VIDEO_UPSCALE_CODECS,
  VIDEO_UPSCALE_MODES,
  VIDEO_UPSCALE_SCALES,
  computeUpscaleOutputSize,
  estimateTotalFrames,
  estimateUpscaleEtaSeconds,
  formatFrameRate,
  isUpscaleOutputTooLarge,
  parseFrameRate,
  planUpscaleBatchFrames,
  resolveRealesrganModel,
  upscaledFileStem,
  type VideoUpscaleCodec,
  type VideoUpscaleMode,
  type VideoUpscaleScale,
} from '../../shared/videoUpscale'

type Input = {id: number; path: string}
export type VideoUpscaleOptions = {
  mode: VideoUpscaleMode
  scale: VideoUpscaleScale
  codec: VideoUpscaleCodec
  /** Empty: next to the original. */
  destination?: string
  addToLibrary?: boolean
}
export type VideoUpscaleStatus = 'queued' | 'downloading' | 'running' | 'encoding' | 'done' | 'error' | 'cancelled'
export type VideoUpscaleItem = Input & {
  status: VideoUpscaleStatus
  progress: number
  downloadPercent?: number
  framesDone?: number
  framesTotal?: number
  etaSeconds?: number
  inputWidth?: number
  inputHeight?: number
  outputWidth?: number
  outputHeight?: number
  outputPath?: string
  mediaId?: number
  error?: string
  warning?: string
}
export type VideoUpscaleJob = {id: string; status: string; items: VideoUpscaleItem[]; createdAt: number; options: VideoUpscaleOptions}

const jobs = new Map<string, VideoUpscaleJob>()
const controllers = new Map<string, AbortController>()
/** Free space the work folder needs beyond one batch of frames. */
const WORK_SPACE_RESERVE_BYTES = 512 * 1024 * 1024
const ENCODER_QUALITY = {h264: {crf: 17, hardware: 65}, hevc: {crf: 19, hardware: 60}} as const

class UpscaleCancelled extends Error {
  constructor() { super('Upscale cancelled') }
}

export function buildUpscaleDecoderArgs(options: {source: string; width: number; height: number; frameRate: string}): string[] {
  return [
    '-hide_banner', '-v', 'error', '-nostdin',
    '-i', options.source,
    '-map', '0:V:0', '-an', '-sn', '-dn',
    '-vf', `scale=${options.width}:${options.height}:flags=bicubic,format=rgb24`,
    '-r', options.frameRate,
    '-f', 'rawvideo', '-pix_fmt', 'rgb24', 'pipe:1',
  ]
}

export function buildUpscaleEncoderArgs(options: {
  source: string
  output: string
  width: number
  height: number
  frameRate: string
  codec: VideoUpscaleCodec
}): string[] {
  const encoder = resolveConversionVideoEncoder(options.codec)
  const quality = ENCODER_QUALITY[options.codec]
  const args = [
    '-hide_banner', '-v', 'error', '-y',
    '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-s', `${options.width}x${options.height}`, '-framerate', options.frameRate, '-i', 'pipe:0',
    '-i', options.source,
    '-map', '0:v:0', '-map', '1:a?',
    // Upscaled output is HD, so it is tagged and converted as BT.709.
    '-vf', 'scale=out_color_matrix=bt709:out_range=tv,format=yuv420p',
    '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709',
    '-c:v', encoder,
  ]
  if (encoder.endsWith('videotoolbox')) {
    args.push('-q:v', String(quality.hardware))
    if (options.codec === 'h264') args.push('-profile:v', 'high')
  } else {
    args.push('-preset', 'medium', '-crf', String(quality.crf))
  }
  if (options.codec === 'hevc') args.push('-tag:v', 'hvc1')
  args.push('-c:a', 'aac', '-b:a', '192k', '-movflags', '+faststart', '-f', 'mp4', options.output)
  return args
}

export function uniqueUpscaleOutput(destination: string, source: string, scale: VideoUpscaleScale): string {
  const stem = upscaledFileStem(path.parse(source).name, scale)
  let n = 1
  let candidate = path.join(destination, `${stem}.mp4`)
  while (fs.existsSync(candidate)) candidate = path.join(destination, `${stem}_${++n}.mp4`)
  return candidate
}

type Running = {proc: ChildProcess; done: Promise<void>}

function startProcess(binary: string, args: string[], options: {signal: AbortSignal; cwd?: string; stdin?: boolean; stdout?: boolean}): Running {
  const proc = spawn(binary, args, {
    cwd: options.cwd,
    stdio: [options.stdin ? 'pipe' : 'ignore', options.stdout ? 'pipe' : 'ignore', 'pipe'],
    windowsHide: true,
  })
  let stderr = ''
  proc.stderr?.on('data', (chunk: Buffer | string) => { stderr = (stderr + chunk.toString()).slice(-8000) })
  proc.stdin?.on('error', () => undefined)
  const kill = () => {
    proc.kill('SIGTERM')
    setTimeout(() => { if (proc.exitCode === null && proc.signalCode === null) proc.kill('SIGKILL') }, 2_000).unref()
  }
  if (options.signal.aborted) kill()
  else options.signal.addEventListener('abort', kill, {once: true})
  const done = new Promise<void>((resolve, reject) => {
    proc.on('error', reject)
    proc.on('close', (code) => {
      options.signal.removeEventListener('abort', kill)
      if (options.signal.aborted) return reject(new UpscaleCancelled())
      if (code === 0) return resolve()
      const tail = stderr.split(/\r?\n/).map((line) => line.trim()).filter((line) => line && !/^\d+(\.\d+)?%$/.test(line)).slice(-6).join('\n')
      reject(new Error(tail || `${path.basename(binary)} exited with code ${code}`))
    })
  })
  done.catch(() => undefined)
  return {proc, done}
}

function stopProcess(running: Running | null) {
  if (running && running.proc.exitCode === null && running.proc.signalCode === null) running.proc.kill('SIGKILL')
}

async function writeToEncoder(stream: Writable, data: Buffer, encoderDone: Promise<void>) {
  if (stream.write(data)) return
  await Promise.race([
    once(stream, 'drain'),
    encoderDone.then(() => { throw new Error('Encoder stopped before all frames were written') }),
  ])
}

async function freeBytes(dir: string): Promise<number | null> {
  try {
    const stats = await fs.promises.statfs(dir)
    return Number(stats.bavail) * Number(stats.bsize)
  } catch {
    return null
  }
}

function frameName(index: number) {
  return `f${String(index).padStart(6, '0')}.png`
}

async function upscaleBatch(options: {
  engine: RealesrganEngine
  model: string
  modelScale: number
  inDir: string
  outDir: string
  count: number
  signal: AbortSignal
  onFrames: (done: number) => void
}) {
  const running = startProcess(options.engine.binaryPath, [
    '-i', options.inDir,
    '-o', options.outDir,
    '-n', options.model,
    '-s', String(options.modelScale),
    '-m', options.engine.modelsDir,
    '-f', 'png',
  ], {signal: options.signal, cwd: path.dirname(options.engine.binaryPath)})
  const timer = setInterval(() => {
    fs.promises.readdir(options.outDir).then((files) => options.onFrames(files.length)).catch(() => undefined)
  }, 1_000)
  try {
    await running.done
  } finally {
    clearInterval(timer)
    stopProcess(running)
  }
  for (let index = 0; index < options.count; index += 1) {
    if (!fs.existsSync(path.join(options.outDir, frameName(index)))) {
      throw new Error('Real-ESRGAN did not produce every frame. The GPU may be out of memory or unsupported (Vulkan is required).')
    }
  }
}

async function processItem(db: ApiDb, item: VideoUpscaleItem, options: VideoUpscaleOptions, signal: AbortSignal) {
  const source = item.path
  if (isVirtualZipPath(source) || !path.isAbsolute(source)) throw new Error('Only local video files can be upscaled')
  if (!fs.existsSync(source)) throw new Error('Source file not found')
  try {
    fs.accessSync(source, fs.constants.R_OK)
  } catch {
    throw new Error('Source file is not readable')
  }

  const probe = await ffprobe(source)
  const video = findPrimaryVideoStream(probe.streams)
  if (!video) throw new Error('Source is not a usable video')
  const {width: rawWidth, height: rawHeight} = getVideoStreamDimensions(probe)
  if (!(rawWidth > 0 && rawHeight > 0)) throw new Error('Source has no usable frame size')
  // Even input sizes keep the decoder, Real-ESRGAN and the encoder on the same frame geometry.
  const inputWidth = Math.max(2, Math.floor(rawWidth / 2) * 2)
  const inputHeight = Math.max(2, Math.floor(rawHeight / 2) * 2)
  const output = computeUpscaleOutputSize(inputWidth, inputHeight, options.scale)
  if (isUpscaleOutputTooLarge(output)) throw new Error(`The result (${output.width}×${output.height}) would exceed 8K. Choose a smaller upscale.`)
  const rate = parseFrameRate(video.avg_frame_rate) || parseFrameRate(video.r_frame_rate)
  if (!rate) throw new Error('Source has no usable frame rate')
  const duration = await resolveFfprobeDuration(source, probe.format?.duration) || 0
  item.inputWidth = inputWidth
  item.inputHeight = inputHeight
  item.outputWidth = output.width
  item.outputHeight = output.height
  item.framesTotal = estimateTotalFrames(video.nb_frames, duration, rate.fps)
  item.framesDone = 0

  const destination = options.destination?.trim() || path.dirname(source)
  fs.mkdirSync(destination, {recursive: true})
  try {
    fs.accessSync(destination, fs.constants.W_OK)
  } catch {
    throw new Error('Destination folder is not writable')
  }

  item.status = 'downloading'
  item.downloadPercent = 0
  const engine = await ensureRealesrganEngine(db, {
    signal,
    onProgress: (loaded, total) => { if (total) item.downloadPercent = Math.min(100, Math.round(loaded / total * 100)) },
  })
  if (signal.aborted) throw new UpscaleCancelled()
  const {model, modelScale} = resolveRealesrganModel(options.mode, options.scale)
  if (!hasRealesrganModel(engine, model, modelScale)) throw new Error(`Real-ESRGAN model ${model} is missing from the engine package`)

  const batchFrames = planUpscaleBatchFrames(output.width, output.height)
  const workRoot = path.join(getModelsRoot(db), 'tmp', 'video-upscale')
  fs.mkdirSync(workRoot, {recursive: true})
  const needed = batchFrames * 3 * (output.width * output.height + inputWidth * inputHeight) + WORK_SPACE_RESERVE_BYTES
  const available = await freeBytes(workRoot)
  if (available != null && available < needed) {
    throw new Error(`Not enough free disk space for upscaling: about ${Math.ceil(needed / 1024 ** 3)} GB is needed in ${workRoot}`)
  }

  const workDir = path.join(workRoot, randomUUID())
  const inDir = path.join(workDir, 'in')
  const outDir = path.join(workDir, 'out')
  const finalPath = uniqueUpscaleOutput(destination, source, options.scale)
  const temp = `${finalPath}.${randomUUID()}.part`
  const frameRate = formatFrameRate(rate)
  const resize = output.width !== inputWidth * modelScale || output.height !== inputHeight * modelScale
  const {default: sharp} = await import('sharp')

  let decoder: Running | null = null
  let encoder: Running | null = null
  item.status = 'running'
  const startedAt = Date.now()
  const reportFrames = (done: number) => {
    item.framesDone = done
    const total = Math.max(item.framesTotal || 0, done)
    item.progress = total > 0 ? Math.min(99, done / total * 100) : 0
    item.etaSeconds = estimateUpscaleEtaSeconds(done, total, Date.now() - startedAt)
  }
  try {
    fs.mkdirSync(inDir, {recursive: true})
    fs.mkdirSync(outDir, {recursive: true})
    const ffmpeg = getFfmpegPath()
    encoder = startProcess(ffmpeg, buildUpscaleEncoderArgs({source, output: temp, width: output.width, height: output.height, frameRate, codec: options.codec}), {signal, stdin: true})
    decoder = startProcess(ffmpeg, buildUpscaleDecoderArgs({source, width: inputWidth, height: inputHeight, frameRate}), {signal, stdout: true})
    const encoderStdin = encoder.proc.stdin!
    const encoderDone = encoder.done

    let written = 0
    let pending = 0
    const flush = async () => {
      if (!pending) return
      await upscaleBatch({engine, model, modelScale, inDir, outDir, count: pending, signal, onFrames: (count) => reportFrames(written + count)})
      for (let index = 0; index < pending; index += 1) {
        if (signal.aborted) throw new UpscaleCancelled()
        let image = sharp(path.join(outDir, frameName(index))).removeAlpha()
        if (resize) image = image.resize(output.width, output.height, {fit: 'fill', kernel: 'lanczos3'})
        const {data, info} = await image.raw().toBuffer({resolveWithObject: true})
        if (info.width !== output.width || info.height !== output.height || info.channels !== 3) {
          throw new Error(`Unexpected upscaled frame size ${info.width}×${info.height}`)
        }
        await writeToEncoder(encoderStdin, data, encoderDone)
        written += 1
        reportFrames(written)
      }
      await fs.promises.rm(inDir, {recursive: true, force: true})
      await fs.promises.rm(outDir, {recursive: true, force: true})
      fs.mkdirSync(inDir, {recursive: true})
      fs.mkdirSync(outDir, {recursive: true})
      pending = 0
    }

    for await (const frame of readRawFrames(decoder.proc.stdout!, inputWidth * inputHeight * 3)) {
      if (signal.aborted) throw new UpscaleCancelled()
      await sharp(frame, {raw: {width: inputWidth, height: inputHeight, channels: 3}})
        .png({compressionLevel: 1})
        .toFile(path.join(inDir, frameName(pending)))
      pending += 1
      if (pending >= batchFrames) await flush()
    }
    await decoder.done
    await flush()
    if (!written) throw new Error('No frames could be decoded from the source')

    item.status = 'encoding'
    encoderStdin.end()
    await encoderDone

    const result = await ffprobe(temp)
    const resultVideo = findPrimaryVideoStream(result.streams)
    if (!resultVideo || Number(resultVideo.width) !== output.width || Number(resultVideo.height) !== output.height) {
      throw new Error('Upscaled file has an unexpected video stream')
    }
    flushFile(temp)
    fs.renameSync(temp, finalPath)
    flushDirectory(path.dirname(finalPath))
    item.outputPath = finalPath

    if (options.addToLibrary !== false) {
      try {
        const sourceRow = createMediaRepository(db.drizzle).findById(item.id)
        const added = await runMediaBulkLiteImport(db.drizzle, {mediaType: {id: sourceRow?.mediaTypeId}, files: [finalPath]})
        item.mediaId = added.addedIds[0]
        if (!item.mediaId) item.warning = 'Upscaled, but the result could not be added to the library'
      } catch (error) {
        item.warning = `Upscaled, but not added to the library: ${error instanceof Error ? error.message : String(error)}`
      }
    }
    item.progress = 100
    item.etaSeconds = undefined
    item.status = 'done'
  } catch (error) {
    stopProcess(decoder)
    stopProcess(encoder)
    await encoder?.done.catch(() => undefined)
    await fs.promises.rm(temp, {force: true}).catch(() => undefined)
    throw signal.aborted ? new UpscaleCancelled() : error
  } finally {
    stopProcess(decoder)
    await fs.promises.rm(workDir, {recursive: true, force: true}).catch(() => undefined)
  }
}

function validateOptions(options: VideoUpscaleOptions) {
  if (!VIDEO_UPSCALE_MODES.includes(options.mode)) throw new Error('Unsupported upscale mode')
  if (!VIDEO_UPSCALE_SCALES.includes(options.scale)) throw new Error('Unsupported upscale factor')
  if (!VIDEO_UPSCALE_CODECS.includes(options.codec)) throw new Error('Unsupported upscale codec')
  const destination = options.destination?.trim()
  if (destination && !path.isAbsolute(destination)) throw new Error('Destination must be an absolute path')
}

export function startVideoUpscale(db: ApiDb, inputs: Input[], options: VideoUpscaleOptions): VideoUpscaleJob {
  assertLibraryOperationAllowed()
  if (!inputs.length) throw new Error('At least one video is required')
  validateOptions(options)
  const job: VideoUpscaleJob = {
    id: randomUUID(),
    status: 'queued',
    items: inputs.map((input) => ({...input, status: 'queued', progress: 0})),
    createdAt: Date.now(),
    options,
  }
  jobs.set(job.id, job)
  const controller = new AbortController()
  controllers.set(job.id, controller)
  void runLibraryOperation(async () => {
    job.status = 'running'
    for (const item of job.items) {
      if (controller.signal.aborted) { item.status = 'cancelled'; continue }
      try {
        await runWithConversionLimit(() => processItem(db, item, options, controller.signal))
      } catch (error) {
        item.status = controller.signal.aborted ? 'cancelled' : 'error'
        item.etaSeconds = undefined
        if (!controller.signal.aborted) item.error = error instanceof Error ? error.message : String(error)
      }
    }
    job.status = controller.signal.aborted ? 'cancelled' : 'done'
    controllers.delete(job.id)
  }).catch((error) => {
    job.status = 'error'
    for (const item of job.items) {
      if (item.status === 'queued') { item.status = 'error'; item.error = error instanceof Error ? error.message : String(error) }
    }
    controllers.delete(job.id)
  })
  return job
}

export function getVideoUpscaleJob(id: string) { return jobs.get(id) || null }
export function cancelVideoUpscale(id: string) {
  const controller = controllers.get(id)
  if (!controller) return false
  controller.abort()
  return true
}

registerBackgroundTaskProvider(() => {
  const tasks: BackgroundTaskProviderItem[] = []
  for (const job of jobs.values()) {
    if (!controllers.has(job.id)) continue
    const item = job.items.find((entry) => ['downloading', 'running', 'encoding'].includes(entry.status))
    tasks.push({
      id: `videoUpscale:${job.id}`,
      kind: 'videoUpscale',
      processed: item?.framesDone || 0,
      total: item?.framesTotal || null,
      unit: 'items',
    })
  }
  return tasks
})
