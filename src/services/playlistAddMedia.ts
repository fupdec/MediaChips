import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {chunkIds} from '@/utils/trashBatches'

/** The server accepts up to 5000 ids in one request. */
const CHUNK_SIZE = 5000

export interface PlaylistAddResult {added: number; existing: number; failedIds: number[]}

/** Adds media to the end of a playlist in the given order. Never throws: failed ids are returned. */
export async function addMediaToPlaylist(playlistId: number, mediaIds: readonly number[]): Promise<PlaylistAddResult> {
  const result: PlaylistAddResult = {added: 0, existing: 0, failedIds: []}
  for (const ids of chunkIds([...new Set(mediaIds)], CHUNK_SIZE)) {
    try {
      const {data} = await typedApi.addManyToPlaylist({playlistId, mediaIds: ids})
      result.added += data.added
      result.existing += data.existing
      result.failedIds.push(...data.missingIds)
    } catch (error) {
      console.error(error)
      result.failedIds.push(...ids)
    }
  }
  return result
}

export function notifyPlaylistAdd(
  result: PlaylistAddResult,
  {title, name, t}: {title: string; name: string; t: (key: string, params: Record<string, string | number>) => string},
) {
  const lines = [
    result.added || (!result.existing && !result.failedIds.length) ? t('playlists.bulk_added', {count: result.added}) : '',
    result.existing ? t('playlists.bulk_existing', {count: result.existing}) : '',
    result.failedIds.length ? t('playlists.bulk_failed', {count: result.failedIds.length}) : '',
  ].filter(Boolean)
  setNotification({
    type: !result.failedIds.length ? 'success' : result.added ? 'warning' : 'error',
    title,
    text: lines.join('\n'),
    context: [name],
  })
}
