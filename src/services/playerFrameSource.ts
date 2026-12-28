import {isRemoteMediaPath} from '@shared/remoteMedia'
import {checkFileExists} from '@/services/fileService'

/**
 * Whether a picture of this media has to come from the player instead of the server reading the file:
 * the file is remote, or the card's own file is gone (an unmounted drive) and a copy is playing.
 */
export async function needsPlayerFrame(
  media: {path?: string | null; hasCopies?: unknown} | null | undefined,
): Promise<boolean> {
  if (!media?.path) return false
  if (isRemoteMediaPath(media.path)) return true
  return Boolean(media.hasCopies) && !await checkFileExists(media.path)
}
