/** Pure planning for AI video upscaling with Real-ESRGAN ncnn-vulkan (no FS / processes). */

export type VideoUpscaleMode = 'fast' | 'quality'
export type VideoUpscaleScale = 2 | 3 | 4
export type VideoUpscaleCodec = 'h264' | 'hevc'

export const VIDEO_UPSCALE_MODES: readonly VideoUpscaleMode[] = ['fast', 'quality']
export const VIDEO_UPSCALE_SCALES: readonly VideoUpscaleScale[] = [2, 3, 4]
export const VIDEO_UPSCALE_CODECS: readonly VideoUpscaleCodec[] = ['h264', 'hevc']

/** 8K UHD: larger frames make the encoders and the frame buffers impractical. */
export const VIDEO_UPSCALE_MAX_OUTPUT = {width: 7680, height: 4320} as const

/** Raw RGB bytes of upscaled frames held on disk at once; bounds the temp folder size. */
export const VIDEO_UPSCALE_BATCH_BUDGET_BYTES = 1536 * 1024 * 1024
const MIN_BATCH_FRAMES = 8
const MAX_BATCH_FRAMES = 240

export type RealesrganModelChoice = {
  model: string
  /** Scale passed to the binary; the encoder resizes to the requested scale when they differ. */
  modelScale: number
}

/**
 * `realesr-animevideov3` is the small video model shipped with ncnn-vulkan (x2/x3/x4).
 * `realesrgan-x4plus` restores more detail but only works at 4× in ncnn-vulkan
 * (other scales scramble tiles, xinntao/Real-ESRGAN-ncnn-vulkan#19), so it is resized afterwards.
 */
export function resolveRealesrganModel(mode: VideoUpscaleMode, scale: VideoUpscaleScale): RealesrganModelChoice {
  if (mode === 'quality') return {model: 'realesrgan-x4plus', modelScale: 4}
  return {model: 'realesr-animevideov3', modelScale: scale}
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

export function upscaledFileStem(name: string, scale: VideoUpscaleScale): string {
  return `${name}_AI_x${scale}`
}

/** Remaining seconds from the observed frame rate of the upscaler; undefined until it is measurable. */
export function estimateUpscaleEtaSeconds(done: number, total: number, elapsedMs: number): number | undefined {
  if (!(done > 0) || !(total > done) || !(elapsedMs > 0)) return undefined
  return Math.round(((total - done) * elapsedMs) / done / 1000)
}
