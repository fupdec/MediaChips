import {parseCloudMediaPath} from '@shared/cloudAccounts'
import {isDriveMediaPath} from '@shared/cloudDrive'
import {isNasMediaPath} from '@shared/remoteMedia'
import {isWebVideoPath} from '@shared/webVideo'

export type PlaybackSourceKind = 'local' | 'nas' | 'gdrive' | 'onedrive' | 'dropbox' | 'web'

const ICONS: Record<PlaybackSourceKind, string> = {
  local: 'mdi-harddisk',
  nas: 'mdi-server-network',
  gdrive: 'mdi-google-drive',
  onedrive: 'mdi-microsoft-onedrive',
  dropbox: 'mdi-dropbox',
  web: 'mdi-web',
}

/** Which source the played file comes from, so a playback error can name the source to fix. */
export function playbackSource(media: {path?: string | null; sourceNames?: string | null} | null | undefined): {
  kind: PlaybackSourceKind
  icon: string
  name: string | null
} | null {
  const path = media?.path
  if (!path) return null
  const kind: PlaybackSourceKind = isNasMediaPath(path) ? 'nas'
    : isDriveMediaPath(path) ? 'gdrive'
      : parseCloudMediaPath(path)?.provider ?? (isWebVideoPath(path) ? 'web' : 'local')
  // Connection names only exist for NAS/cloud locations; local files and web links have none.
  const name = kind === 'local' || kind === 'web' ? null : media.sourceNames?.trim() || null
  return {kind, icon: ICONS[kind], name}
}
