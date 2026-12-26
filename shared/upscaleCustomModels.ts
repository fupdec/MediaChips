/** Pure rules for user-supplied Real-ESRGAN ncnn models (`name.param` + `name.bin`); no FS. */

import type {VideoUpscaleScale} from './videoUpscale'

export const CUSTOM_UPSCALE_MODEL_EXTENSIONS = ['.param', '.bin'] as const
export const CUSTOM_UPSCALE_IMPORT_EXTENSIONS = ['.param', '.bin', '.zip'] as const
/** ncnn `.param` files are text graphs of a few hundred KB; anything far larger is not a model graph. */
export const CUSTOM_UPSCALE_PARAM_MAX_BYTES = 8 * 1024 * 1024
export const CUSTOM_UPSCALE_UPLOAD_MAX_BYTES = 2 * 1024 ** 3

export type CustomUpscaleModelProblem = 'name' | 'missing_param' | 'missing_bin' | 'format' | 'blobs' | 'scale'

export type CustomUpscaleModelInfo = {
  id: string
  /** Native scale of the network, read from the file name (`x2`, `2x`, …); 4 when the name says nothing. */
  scale: VideoUpscaleScale
  sizeBytes: number
  valid: boolean
  problem?: CustomUpscaleModelProblem
}

const ID_PATTERN = /^[A-Za-z0-9][A-Za-z0-9._+() -]{0,99}$/

/** The id is passed to the engine as a file stem, so it must never contain path separators. */
export function isCustomUpscaleModelId(value: unknown): value is string {
  return typeof value === 'string' && ID_PATTERN.test(value) && !value.includes('..') && value.trim() === value
}

/**
 * Same convention as Upscayl and the model databases: `x2` / `2x` in the name is the network scale.
 * `null` for scales the ncnn-vulkan binary rejects (it only runs 2×, 3× and 4×).
 */
export function detectCustomUpscaleModelScale(id: string): VideoUpscaleScale | null {
  const match = id.match(/(?:^|[^a-z0-9])x(\d+)(?![0-9])/i) || id.match(/(?:^|[^0-9])(\d+)x(?![0-9])/i)
  if (!match) return 4
  const scale = Number(match[1])
  return scale === 2 || scale === 3 || scale === 4 ? scale : null
}

/** realesrgan-ncnn-vulkan feeds the blob `data` and reads the blob `output`; other graphs fail at run time. */
export function inspectNcnnParam(text: string): {ok: true} | {ok: false; problem: 'format' | 'blobs'} {
  const lines = text.split(/\r?\n/)
  if (lines[0]?.trim() !== '7767517') return {ok: false, problem: 'format'}
  const hasInput = lines.some((line) => /^Input\s/.test(line) && /\sdata(\s|$)/.test(line))
  const hasOutput = lines.some((line) => /\soutput(\s|$)/.test(line))
  return hasInput && hasOutput ? {ok: true} : {ok: false, problem: 'blobs'}
}

export function splitCustomUpscaleFileName(fileName: string): {id: string; extension: string} | null {
  const dot = fileName.lastIndexOf('.')
  if (dot <= 0) return null
  const extension = fileName.slice(dot).toLowerCase()
  if (!(CUSTOM_UPSCALE_IMPORT_EXTENSIONS as readonly string[]).includes(extension)) return null
  return {id: fileName.slice(0, dot), extension}
}
