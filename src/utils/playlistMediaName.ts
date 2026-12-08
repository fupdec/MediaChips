import type {PlaylistMediaLink} from '@shared/entities/playlist'

export function playlistMediaName(item: PlaylistMediaLink): string {
  return item.media?.name?.trim() || item.medium?.name?.trim() || String(item.mediaId)
}
