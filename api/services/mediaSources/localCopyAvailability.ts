import type {MediaCopy} from '../../../shared/mediaCopies'
import {isRemoteMediaPath} from '../../../shared/remoteMedia'
import {checkFilesExist} from '../checkFilesExist'

/** Long enough for a healthy disk, short enough not to hold the list on a sleeping drive or a hung share. */
export const LOCAL_COPY_CHECK_TIMEOUT_MS = 1_500

type CheckExists = (path: string) => Promise<boolean>
const existsOnDisk: CheckExists = async path => Boolean((await checkFilesExist([path]))[path])

/** Resolves to undefined when the disk fails or does not answer in time. */
async function checkInTime(path: string, exists: CheckExists, timeoutMs: number): Promise<boolean | undefined> {
  let timer: ReturnType<typeof setTimeout> | undefined
  const late = new Promise<undefined>(resolve => { timer = setTimeout(() => resolve(undefined), timeoutMs) })
  try {
    return await Promise.race([exists(path).catch(() => undefined), late])
  } finally { clearTimeout(timer) }
}

/**
 * Local originals have no recorded status, so look at the disk when the copies are shown.
 * Network copies keep the last recorded status: checking them would contact their source.
 * The answer is for display only and is not stored.
 */
export async function withLocalAvailability<T extends MediaCopy>(copies: T[],
  {exists = existsOnDisk, timeoutMs = LOCAL_COPY_CHECK_TIMEOUT_MS}: {exists?: CheckExists; timeoutMs?: number} = {}): Promise<T[]> {
  return Promise.all(copies.map(async copy => {
    // Web video addresses are listed as local too, but have no file to look for.
    if (copy.provider !== 'local' || isRemoteMediaPath(copy.path)) return copy
    const found = await checkInTime(copy.path, exists, timeoutMs)
    return {...copy, availability: found === undefined ? 'unknown' as const : found ? 'available' as const : 'unavailable' as const}
  }))
}
