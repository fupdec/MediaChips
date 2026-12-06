import {parseCloudMediaPath} from '@shared/cloudAccounts'
import {isDriveMediaPath} from '@shared/cloudDrive'
import {isNasMediaPath} from '@shared/remoteMedia'
import {isWebVideoPath} from '@shared/webVideo'
import type {PlaybackSourceInfo} from '@shared/webVideo'

export type PlaybackSourceKind = 'local' | 'nas' | 'gdrive' | 'onedrive' | 'dropbox' | 'web'

const ICONS: Record<PlaybackSourceKind, string> = {
  local: 'mdi-harddisk',
  nas: 'mdi-server-network',
  gdrive: 'mdi-google-drive',
  onedrive: 'mdi-microsoft-onedrive',
  dropbox: 'mdi-dropbox',
  web: 'mdi-web',
}

export type PlaybackSource = {kind: PlaybackSourceKind; icon: string; name: string | null; offline: boolean}

/**
 * Which source the played file comes from, so a playback error can name the source to fix.
 * Only what is actually played is shown: the server-reported source (the chosen copy or the offline cache).
 * Without a report the card path is used only when it is the sole candidate (no copies), never a guess.
 */
export function playbackSource(
  media: {path?: string | null; pathSourceName?: string | null; hasCopies?: boolean | number} | null | undefined,
  reported?: PlaybackSourceInfo | null,
): PlaybackSource | null {
  if (reported) {
    return {kind: reported.provider, icon: reported.offline ? 'mdi-download-circle-outline' : ICONS[reported.provider],
      name: reported.name?.trim() || null, offline: reported.offline}
  }
  const path = media?.path
  // With copies the server picks one; until it reports which, the played source is unknown.
  if (!path || media.hasCopies) return null
  const kind: PlaybackSourceKind = isNasMediaPath(path) ? 'nas'
    : isDriveMediaPath(path) ? 'gdrive'
      : parseCloudMediaPath(path)?.provider ?? (isWebVideoPath(path) ? 'web' : 'local')
  // Connection names only exist for NAS/cloud locations; local files and web links have none.
  const name = kind === 'local' || kind === 'web' ? null : media.pathSourceName?.trim() || null
  return {kind, icon: ICONS[kind], name, offline: false}
}
