import {
  VIDEO_UPSCALE_CODECS,
  VIDEO_UPSCALE_MODES,
  VIDEO_UPSCALE_SCALES,
  isVideoUpscalePreviewSeconds,
  type VideoUpscaleCodec,
  type VideoUpscaleMode,
  type VideoUpscalePreviewSeconds,
  type VideoUpscaleScale,
} from '@shared/videoUpscale'
import {isCustomUpscaleModelId} from '@shared/upscaleCustomModels'
import {isUpscaleCatalogKey} from '@shared/upscaleModelCatalog'

const STORAGE_KEY = 'mediachips.videoUpscale.options'

export interface VideoUpscalePrefs {
  mode: VideoUpscaleMode
  /** Last chosen catalog model of the "Other model" choice. */
  catalogModel: string
  /** Last chosen model from the custom models folder; may no longer exist there. */
  customModel: string
  scale: VideoUpscaleScale
  codec: VideoUpscaleCodec
  destination: string
  addToLibrary: boolean
  previewSeconds: VideoUpscalePreviewSeconds
}

export const DEFAULT_VIDEO_UPSCALE_PREFS: Readonly<VideoUpscalePrefs> = {
  mode: 'fast',
  catalogModel: '',
  customModel: '',
  scale: 2,
  codec: 'h264',
  destination: '',
  addToLibrary: true,
  previewSeconds: 5,
}

/** The last choices of the upscale dialog; anything unknown or damaged falls back to the default. */
export function loadVideoUpscalePrefs(): VideoUpscalePrefs {
  const defaults = {...DEFAULT_VIDEO_UPSCALE_PREFS}
  try {
    const data = JSON.parse(localStorage.getItem(STORAGE_KEY) || 'null')
    if (!data || typeof data !== 'object' || Array.isArray(data)) return defaults
    const catalogModel = isUpscaleCatalogKey(data.catalogModel) ? data.catalogModel : defaults.catalogModel
    const customModel = isCustomUpscaleModelId(data.customModel) ? data.customModel : defaults.customModel
    let mode: VideoUpscaleMode = VIDEO_UPSCALE_MODES.includes(data.mode) ? data.mode : defaults.mode
    if ((mode === 'custom' && !customModel) || (mode === 'catalog' && !catalogModel)) mode = defaults.mode
    return {
      mode,
      catalogModel,
      customModel,
      scale: VIDEO_UPSCALE_SCALES.includes(data.scale) ? data.scale : defaults.scale,
      codec: VIDEO_UPSCALE_CODECS.includes(data.codec) ? data.codec : defaults.codec,
      destination: typeof data.destination === 'string' ? data.destination : defaults.destination,
      addToLibrary: typeof data.addToLibrary === 'boolean' ? data.addToLibrary : defaults.addToLibrary,
      previewSeconds: isVideoUpscalePreviewSeconds(data.previewSeconds) ? data.previewSeconds : defaults.previewSeconds,
    }
  } catch {
    return defaults
  }
}

export function saveVideoUpscalePrefs(prefs: VideoUpscalePrefs): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs))
  } catch {
    // The dialog keeps working with the defaults when storage is blocked or full.
  }
}
