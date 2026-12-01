import {typedApi} from '@/services/typedApi'

export interface SceneIdentificationRecord {
  mediaId: number
  status: 'matched' | 'not_found'
  sceneId?: string | null
  method?: 'oshash' | 'search' | 'review' | 'manual' | null
  confidence?: number | null
}

/**
 * Remember lookup outcomes on the server. Fire-and-forget on purpose: failing to record must
 * never fail (or undo) a metadata update that already went through.
 */
export async function recordSceneIdentifications(items: SceneIdentificationRecord[]): Promise<void> {
  if (!items.length) return
  try {
    await typedApi.recordSceneIdentifications({items})
  } catch (error) {
    console.warn('Could not record scene lookup:', error)
  }
}

/** Files of a media type that were never looked up (or, on retry, not found last time). */
export async function fetchUnidentifiedMediaIds(
  mediaTypeId: number,
  {includeNotFound = false}: {includeNotFound?: boolean} = {},
): Promise<number[]> {
  const {data} = await typedApi.getUnidentifiedScenes({mediaTypeId, includeNotFound})
  return data.ids
}
