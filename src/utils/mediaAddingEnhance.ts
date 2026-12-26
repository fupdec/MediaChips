import {MODEL_DOWNLOAD_SIZES_MB, type ModelDownloadKind} from '@/services/modelDownloadConsent'

/** In the order they run: tags first, moving files last. */
const STEPS = ['pathTags', 'grids', 'faces', 'clip', 'chapters', 'neighborTags', 'scrape', 'organize'] as const

export type EnhanceStep = typeof STEPS[number]
export type EnhanceSelection = Record<EnhanceStep | 'blindFaceTags', boolean>

export interface EnhanceContext {
  video: boolean
  /** Files stay in a remote source: only their names are at hand. */
  remote: boolean
  sceneScrape: boolean
}

/** Useful for everyone, needs no decisions and moves nothing on disk. */
export function defaultEnhanceSelection(blindFaceTags = false): EnhanceSelection {
  return {
    pathTags: true, grids: true, clip: true,
    faces: false, chapters: false, neighborTags: false, scrape: false, organize: false,
    blindFaceTags,
  }
}

export function availableEnhanceSteps({video, remote, sceneScrape}: EnhanceContext): EnhanceStep[] {
  return STEPS.filter((step) => {
    if (step === 'pathTags') return true
    if (remote) return false
    if (step === 'organize') return true
    return video && (step !== 'scrape' || sceneScrape)
  })
}

export function selectedEnhanceSteps(selection: EnhanceSelection, available: EnhanceStep[]): EnhanceStep[] {
  return available.filter((step) => selection[step])
}

/** Megabytes of models to download before the step can run. */
export function enhanceDownloads(missing: Record<ModelDownloadKind, boolean>): Partial<Record<EnhanceStep, number>> {
  const size = (...kinds: ModelDownloadKind[]) => kinds
    .reduce((sum, kind) => sum + (missing[kind] ? MODEL_DOWNLOAD_SIZES_MB[kind] : 0), 0)
  return {faces: size('faceDetect', 'faceEmbed'), clip: size('clip')}
}

/** Videos among the added files. Older entries have no type of their own and follow the run's type. */
export function addedVideoEntries<T extends {mediaType?: string | null}>(entries: T[], runType: string | null | undefined): T[] {
  return entries.filter((entry) => String(entry.mediaType ?? runType ?? '').toLowerCase() === 'video')
}
