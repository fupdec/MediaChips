import {typedApi} from '@/services/typedApi'
import type {MediaItem, SavedFilter} from '@/types/stores'

export type PlaylistKind = 'manual' | 'smart'

/** The files of a playlist in playback order, ready for the player. */
export async function loadPlaylistItems(kind: PlaylistKind, id: number): Promise<MediaItem[]> {
  const items = kind === 'smart'
    ? (await typedApi.getSavedFilterMedia(id, {mode: 'play'})).data?.items || []
    : ((await typedApi.getMediaInPlaylist(id)).data || []).map((link) => link.media as MediaItem | undefined)
  return items
    .filter((item): item is MediaItem => Boolean(item?.id || item?.path))
    .map((item) => ({...item, tags: item.tags || [], values: item.values || [], key: String(item.id)}))
}

/**
 * The conditions of a smart playlist. Asks without a scope: the saved filters in the items store belong to the
 * list that was opened last, which may be another media type.
 */
export async function loadSmartPlaylistFilter(id: number): Promise<SavedFilter | null> {
  const saved = (await typedApi.findSavedFiltersHydrated({})).data || []
  return (saved.find((filter) => Number(filter.id) === Number(id)) as SavedFilter | undefined) ?? null
}
