import {isRemoteMediaPath} from '@shared/remoteMedia'
import {isWebVideoPath} from '@shared/webVideo'
import type {MediaCopy} from '@shared/mediaCopies'

export type MediaFileAction = 'editPath' | 'rename' | 'move' | 'relink' | 'download' | 'transfer' | 'detach' | 'delete'

/** Web video addresses are listed as local too, but have no file on disk. */
export const isLocalFile = (copy: MediaCopy) => copy.provider === 'local' && !isRemoteMediaPath(copy.path)

// The offline cache resolves the card's path by media ID, independently of the preferred copy.
export const canSaveOffline = (copy: MediaCopy) => Boolean(copy.primary) && copy.provider !== 'local'

/** The card's own file is gone: finding it is the first thing to do, so it gets a button in the row. */
export const needsRelink = (copy: MediaCopy) => Boolean(copy.primary) && isLocalFile(copy) && copy.availability === 'unavailable'

/**
 * Menu of one file of a card. The card's own local file is renamed and moved by editing its path; only the card's
 * own file can be relinked. An action offered as a button in the row is not repeated here.
 */
export function mediaFileActions(copy: MediaCopy, multiple: boolean): MediaFileAction[] {
  const detach: MediaFileAction[] = multiple && copy.verified ? ['detach'] : []
  if (isWebVideoPath(copy.path)) return detach
  const missing = needsRelink(copy)
  const change: MediaFileAction[] = !copy.primary || !isLocalFile(copy) ? ['rename', 'move'] : missing ? [] : ['editPath']
  return [...change, ...(copy.primary && !missing ? ['relink' as const] : []), 'download', 'transfer', ...detach, 'delete']
}
