import type {MediaType} from '@/types/media'
import {isVideoMediaType} from '@/utils/mediaType'

/** Trimmed key is enough to enable Find scenes; server cleans Bearer/quotes. */
export function hasTpdbApiKey(value?: string | null): boolean {
  return String(value || '').trim().length > 0
}

/**
 * TPDB key is app-global (config.json). Settings store is a mirror after migrate;
 * prefer either non-empty value so a fresh library still shows the saved key.
 */
export function readTpdbApiKeyForUi(
  settingsValue?: string | null,
  configValue?: string | null,
): string {
  const fromSettings = String(settingsValue || '').trim()
  if (fromSettings) return fromSettings
  return String(configValue || '').trim()
}

export function resolveVideoMediaTypeId(
  mediaTypes: MediaType[] | null | undefined,
): number | null {
  const video = mediaTypes?.find(isVideoMediaType)
  const id = Number(video?.id)
  return Number.isFinite(id) && id > 0 ? id : null
}

export type AdultSetupFindScenesOutcome =
  | 'started'
  | 'no_api_key'
  | 'no_media_type'
  | 'no_videos'

/**
 * Pure gates before ensure/scrape. Callers save the key, ensure meta, then run the batch.
 */
export function gateAdultSetupFindScenes({
  apiKey,
  mediaTypeId,
  videoCount,
}: {
  apiKey?: string | null
  mediaTypeId: number | null
  videoCount: number
}): AdultSetupFindScenesOutcome {
  if (!hasTpdbApiKey(apiKey)) return 'no_api_key'
  if (mediaTypeId == null || mediaTypeId <= 0) return 'no_media_type'
  if (videoCount <= 0) return 'no_videos'
  return 'started'
}
