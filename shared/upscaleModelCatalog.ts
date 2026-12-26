/** Curated free ncnn models for AI video upscale; downloaded on demand from their upstream repositories. */

import type {VideoUpscaleScale} from './videoUpscale'

export type UpscaleCatalogTag = 'video' | 'photo' | 'anime' | 'restore' | 'denoise' | 'sharp'
export type UpscaleCatalogSpeed = 'fast' | 'slow'

export type UpscaleCatalogModel = {
  /** Stable key used in settings, requests and i18n (`upscale_models.catalog.<key>`). */
  key: string
  /** File stem on disk and the `-n` argument of the engine. */
  file: string
  name: string
  author: string
  license: string
  /** Weights forbid commercial use; shown next to the license. */
  nonCommercial?: boolean
  scale: VideoUpscaleScale
  speed: UpscaleCatalogSpeed
  tags: UpscaleCatalogTag[]
  /** Exact size of the `.bin`; a different size means a broken or changed download. */
  binBytes: number
  paramUrl: string
  binUrl: string
}

const UPSCAYL = 'https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models'
const UPSCAYL_CUSTOM = 'https://raw.githubusercontent.com/upscayl/custom-models/main/models'

function entry(base: string, file: string, model: Omit<UpscaleCatalogModel, 'file' | 'paramUrl' | 'binUrl'>): UpscaleCatalogModel {
  return {...model, file, paramUrl: `${base}/${file}.param`, binUrl: `${base}/${file}.bin`}
}

export const UPSCALE_MODEL_CATALOG: readonly UpscaleCatalogModel[] = [
  entry(UPSCAYL_CUSTOM, 'RealESRGAN_General_x4_v3', {
    key: 'general_v3', name: 'Real-ESRGAN General v3', author: 'Xintao Wang', license: 'BSD-3-Clause',
    scale: 4, speed: 'fast', tags: ['video', 'photo'], binBytes: 2_435_272,
  }),
  entry(UPSCAYL_CUSTOM, 'RealESRGAN_General_WDN_x4_v3', {
    key: 'general_wdn_v3', name: 'Real-ESRGAN General WDN v3', author: 'Xintao Wang', license: 'BSD-3-Clause',
    scale: 4, speed: 'fast', tags: ['video', 'denoise'], binBytes: 2_435_272,
  }),
  entry(UPSCAYL_CUSTOM, '4xLSDIRCompactC3', {
    key: 'lsdir_compact_c3', name: '4x LSDIR Compact C3', author: 'Phhofm', license: 'CC-BY-4.0',
    scale: 4, speed: 'fast', tags: ['video', 'restore'], binBytes: 1_247_368,
  }),
  entry(UPSCAYL_CUSTOM, 'realesr-animevideov3-x2', {
    key: 'anime_video_x2', name: 'Real-ESRGAN AnimeVideo v3 2×', author: 'Xintao Wang', license: 'BSD-3-Clause',
    scale: 2, speed: 'fast', tags: ['anime', 'video'], binBytes: 1_247_368,
  }),
  entry(UPSCAYL, 'high-fidelity-4x', {
    key: 'hfa2k', name: '4x HFA2k (High Fidelity)', author: 'Phhofm', license: 'CC-BY-4.0',
    scale: 4, speed: 'slow', tags: ['photo', 'video'], binBytes: 33_424_520,
  }),
  entry(UPSCAYL_CUSTOM, '4xLSDIRplusC', {
    key: 'lsdir_plus_c', name: '4x LSDIR+C', author: 'Phhofm', license: 'CC-BY-4.0',
    scale: 4, speed: 'slow', tags: ['restore', 'photo'], binBytes: 33_424_520,
  }),
  entry(UPSCAYL_CUSTOM, '4xNomos8kSC', {
    key: 'nomos8k_sc', name: '4x Nomos8k SC', author: 'Phhofm', license: 'CC-BY-4.0',
    scale: 4, speed: 'slow', tags: ['photo', 'sharp'], binBytes: 33_424_520,
  }),
  entry(UPSCAYL_CUSTOM, '4x_NMKD-Siax_200k', {
    key: 'nmkd_siax', name: '4x NMKD Siax', author: 'NMKD', license: 'WTFPL',
    scale: 4, speed: 'slow', tags: ['photo', 'restore'], binBytes: 66_793_352,
  }),
  entry(UPSCAYL, 'ultrasharp-4x', {
    key: 'ultrasharp', name: '4x UltraSharp', author: 'Kim2091', license: 'CC-BY-NC-SA-4.0', nonCommercial: true,
    scale: 4, speed: 'slow', tags: ['sharp', 'photo'], binBytes: 33_424_520,
  }),
  entry(UPSCAYL, 'remacri-4x', {
    key: 'remacri', name: '4x Remacri', author: 'foolhardy', license: 'CC-BY-NC-SA-4.0', nonCommercial: true,
    scale: 4, speed: 'slow', tags: ['photo', 'restore'], binBytes: 33_424_520,
  }),
]

/** Models behind the Fast and Quality modes of the upscale dialog. */
export const UPSCALE_DEFAULT_MODELS = {fast: 'general_v3', quality: 'hfa2k'} as const

export function findUpscaleCatalogModel(key: unknown): UpscaleCatalogModel | null {
  return typeof key === 'string' ? UPSCALE_MODEL_CATALOG.find((model) => model.key === key) ?? null : null
}

export function isUpscaleCatalogKey(value: unknown): value is string {
  return findUpscaleCatalogModel(value) != null
}

export type UpscaleCatalogModelStatus = {
  key: string
  installed: boolean
  /** 0–100 while a download runs; null when the size is not known yet. */
  downloadPercent?: number | null
  downloading?: boolean
  error?: string
}
