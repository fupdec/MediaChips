/** Pure planning for AI video upscaling with Real-ESRGAN ncnn-vulkan (no FS / processes). */

import {UPSCALE_DEFAULT_MODELS} from './upscaleModelCatalog'

/** `catalog` runs a model from the built-in catalog (`catalogModel`), `custom` a user file (`customModel`). */
export type VideoUpscaleMode = 'fast' | 'quality' | 'catalog' | 'custom'
export type VideoUpscaleBuiltinMode = 'fast' | 'quality'
export type VideoUpscaleScale = 2 | 3 | 4
export type VideoUpscaleCodec = 'h264' | 'hevc'

export const VIDEO_UPSCALE_MODES: readonly VideoUpscaleMode[] = ['fast', 'quality', 'catalog', 'custom']
export const VIDEO_UPSCALE_SCALES: readonly VideoUpscaleScale[] = [2, 3, 4]
export const VIDEO_UPSCALE_CODECS: readonly VideoUpscaleCodec[] = ['h264', 'hevc']

/** 8K UHD: larger frames make the encoders and the frame buffers impractical. */
export const VIDEO_UPSCALE_MAX_OUTPUT = {width: 7680, height: 4320} as const

/** Raw RGB bytes of upscaled frames held on disk at once; bounds the temp folder size. */
export const VIDEO_UPSCALE_BATCH_BUDGET_BYTES = 1536 * 1024 * 1024
const MIN_BATCH_FRAMES = 8
const MAX_BATCH_FRAMES = 240

/**
 * Catalog key a run uses, or null for a user model from the custom folder.
 * Every model runs at its native scale (other scales scramble tiles, xinntao/Real-ESRGAN-ncnn-vulkan#19); frames are resized afterwards.
 */
export function resolveUpscaleCatalogKey(options: {mode: VideoUpscaleMode; catalogModel?: string}): string | null {
  if (options.mode === 'fast' || options.mode === 'quality') return UPSCALE_DEFAULT_MODELS[options.mode]
  if (options.mode === 'catalog') return options.catalogModel || null
  return null
}

const even = (value: number) => Math.max(2, Math.round(value / 2) * 2)

/** Encoders need even dimensions for yuv420p. */
export function computeUpscaleOutputSize(width: number, height: number, scale: number): {width: number; height: number} {
  return {width: even(width * scale), height: even(height * scale)}
}

export function isUpscaleOutputTooLarge(size: {width: number; height: number}): boolean {
  const long = Math.max(size.width, size.height)
  const short = Math.min(size.width, size.height)
  return long > VIDEO_UPSCALE_MAX_OUTPUT.width || short > VIDEO_UPSCALE_MAX_OUTPUT.height
}

export type FrameRate = {num: number; den: number; fps: number}

/** Parses ffprobe rates such as `30000/1001`, `25/1` or `29.97`. */
export function parseFrameRate(value: unknown): FrameRate | null {
  const text = String(value ?? '').trim()
  if (!text) return null
  const fraction = text.match(/^(\d+(?:\.\d+)?)\s*\/\s*(\d+(?:\.\d+)?)$/)
  if (fraction) {
    const num = Number(fraction[1])
    const den = Number(fraction[2])
    if (!(num > 0) || !(den > 0)) return null
    const fps = num / den
    return fps > 0 && fps <= 1000 ? {num, den, fps} : null
  }
  const fps = Number(text)
  if (!(fps > 0) || fps > 1000) return null
  return {num: fps, den: 1, fps}
}

export function formatFrameRate(rate: FrameRate): string {
  return rate.den === 1 ? String(rate.num) : `${rate.num}/${rate.den}`
}

/** Frames per Real-ESRGAN batch so input and output PNGs stay within the disk budget. */
export function planUpscaleBatchFrames(outputWidth: number, outputHeight: number, budgetBytes = VIDEO_UPSCALE_BATCH_BUDGET_BYTES): number {
  const frameBytes = Math.max(1, outputWidth * outputHeight * 3)
  const frames = Math.floor(budgetBytes / frameBytes)
  return Math.max(MIN_BATCH_FRAMES, Math.min(MAX_BATCH_FRAMES, frames))
}

export function estimateTotalFrames(nbFrames: unknown, durationSeconds: number, fps: number): number {
  const counted = Number(nbFrames)
  if (Number.isFinite(counted) && counted > 0) return Math.round(counted)
  if (!(durationSeconds > 0) || !(fps > 0)) return 0
  return Math.max(1, Math.round(durationSeconds * fps))
}

export function upscaledFileStem(name: string, scale: VideoUpscaleScale, previewSeconds?: number): string {
  return previewSeconds ? `${name}_AI_x${scale}_preview_${previewSeconds}s` : `${name}_AI_x${scale}`
}

/** Lengths of a trial export in seconds. */
export const VIDEO_UPSCALE_PREVIEW_SECONDS = [1, 2, 5, 30, 60] as const
export type VideoUpscalePreviewSeconds = typeof VIDEO_UPSCALE_PREVIEW_SECONDS[number]

export function isVideoUpscalePreviewSeconds(value: unknown): value is VideoUpscalePreviewSeconds {
  return VIDEO_UPSCALE_PREVIEW_SECONDS.includes(value as VideoUpscalePreviewSeconds)
}

/** The trial window is taken from the middle, where intros and black frames are rare. */
export function planUpscalePreviewWindow(durationSeconds: number, length: number): {startSeconds: number; durationSeconds: number} {
  if (!(durationSeconds > 0)) return {startSeconds: 0, durationSeconds: length}
  const span = Math.min(length, durationSeconds)
  return {startSeconds: Math.max(0, Math.round((durationSeconds - span) / 2 * 1000) / 1000), durationSeconds: span}
}

/** Timestamp for a single test frame; defaults to the middle of the video to avoid intros and end credits. */
export function planUpscaleTestFrameTimestamp(durationSeconds: number, position = 0.5): number {
  if (!Number.isFinite(durationSeconds) || durationSeconds <= 0) return 0
  const ratio = Number.isFinite(position) ? Math.min(1, Math.max(0, position)) : 0.5
  const raw = durationSeconds * ratio
  const maxTimestamp = durationSeconds > 0.2 ? durationSeconds - 0.1 : durationSeconds
  return Math.max(0, Math.round(Math.min(raw, maxTimestamp) * 1000) / 1000)
}

/** Time a full run of a video would take at the speed measured on its trial export. */
export function estimateFullUpscaleSeconds(previewElapsedMs: number, previewSeconds: number, videoDurationSeconds: number): number | undefined {
  if (!(previewElapsedMs > 0) || !(previewSeconds > 0) || !(videoDurationSeconds > 0)) return undefined
  // A video shorter than the trial was processed whole.
  const processed = Math.min(previewSeconds, videoDurationSeconds)
  return Math.round(previewElapsedMs / 1000 / processed * videoDurationSeconds)
}

/** Remaining seconds from the observed frame rate of the upscaler; undefined until it is measurable. */
export function estimateUpscaleEtaSeconds(done: number, total: number, elapsedMs: number): number | undefined {
  if (!(done > 0) || !(total > done) || !(elapsedMs > 0)) return undefined
  return Math.round(((total - done) * elapsedMs) / done / 1000)
}
