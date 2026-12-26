import {mediaComicsApi} from '@/services/typedApi/mediaComics'
import type {ComicDetails} from '@shared/comics'

const CONCURRENCY = 2

let running = 0
const waiting: Array<() => void> = []
const attempts = new Map<number, Promise<ComicDetails | null>>()

/**
 * Asks the server for a missing cover, once per comic and session: a fast import reads no files, and a comic that
 * cannot be read would otherwise be unpacked again on every scroll. Two at a time, so a wall of new comics does not
 * hold every connection of the browser.
 */
export function ensureComicCover(mediaId: number): Promise<ComicDetails | null> {
  const known = attempts.get(mediaId)
  if (known) return known
  const attempt = (async () => {
    if (running >= CONCURRENCY) await new Promise<void>((resolve) => { waiting.push(resolve) })
    else running += 1
    try {
      return (await mediaComicsApi.details(mediaId)).data
    } catch {
      return null
    } finally {
      const next = waiting.shift()
      if (next) next()
      else running -= 1
    }
  })()
  attempts.set(mediaId, attempt)
  return attempt
}
