import type {ApiDb} from '../types/db'
import {createSettingsRepository} from '../db/repositories/settings'
import {ffprobe} from '../utils/ffmpeg'
import {findPrimaryVideoStream, getStreamDisplayDimensions} from '../utils/ffprobeMath'
import {pinSourceDb} from './mediaSources/context'
import {onLibraryRestoreStart, runLibraryBackgroundTask} from './libraryMaintenance'
import {trackBackgroundWork} from './backgroundTasks'
import {resolveExistingPath} from './contentHash'
import {invalidateMediaDerivedCaches} from './mediaCacheInvalidation'
import {listOtherClientsHeavyKinds} from './heavyTaskLeases'

/**
 * Last media id whose stored video size was re-read, or 'done'. Stored in the library, so the
 * one-time pass resumes after a restart and runs once per library (a restored backup starts over).
 */
export const VIDEO_DIMENSIONS_REPROBE_SETTING = 'videoDimensionsReprobeV1'
const BATCH = 32

/** Local, live videos that already have a stored size; remote files are left for their own probes. */
const NEXT_VIDEOS_SQL = `
  SELECT m.id, m.path, vm.width, vm.height
  FROM media m
  INNER JOIN mediaTypes mt ON mt.id = m.mediaTypeId
  INNER JOIN videoMetadata vm ON vm.mediaId = m.id
  WHERE m.id > ? AND mt.type = 'video'
    AND instr(m.path, '://') = 0
    AND COALESCE(m.deletedAt, '') = ''
    AND vm.width > 0 AND vm.height > 0
  ORDER BY m.id
  LIMIT ?
`

type VideoRow = {id: number; path: string; width: number; height: number}
export type VideoDimensionsReprobeResult = 'updated' | 'unchanged' | 'missing' | 'failed'

type ProbeDimensions = (path: string) => Promise<{width: number; height: number} | null>

const probeDisplayDimensions: ProbeDimensions = async (path) => {
  const probe = await ffprobe(path)
  const {width, height} = getStreamDisplayDimensions(findPrimaryVideoStream(probe.streams))
  return width > 0 && height > 0 ? {width, height} : null
}

/**
 * Re-reads one video's size. Older versions took the size from embedded cover art (a 4K file
 * listed as 720p) and ignored phone rotation (portrait clips stored as landscape).
 */
export async function reprobeVideoDimensions(
  db: ApiDb,
  row: VideoRow,
  probe: ProbeDimensions = probeDisplayDimensions,
): Promise<VideoDimensionsReprobeResult> {
  const resolved = await resolveExistingPath(row.path)
  if (!resolved) return 'missing'
  let size: {width: number; height: number} | null
  try {
    size = await probe(resolved)
  } catch {
    return 'failed'
  }
  if (!size) return 'failed'
  if (size.width === Number(row.width) && size.height === Number(row.height)) return 'unchanged'
  db.sqlite.prepare('UPDATE videoMetadata SET width = ?, height = ? WHERE mediaId = ?')
    .run(size.width, size.height, row.id)
  return 'updated'
}

/** One-time background pass over local videos; a few files per tick, paused while heavy tasks run. */
export function createVideoDimensionsReprobe(db: ApiDb, options: {probe?: ProbeDimensions} = {}) {
  let running = false, disposed = false, aborted = false
  const unsubscribe = onLibraryRestoreStart(() => { aborted = true })
  return {
    async tick() {
      return runLibraryBackgroundTask(async () => {
        if (running || disposed || listOtherClientsHeavyKinds(null).length) return
        running = true
        aborted = false
        try {
          const pinned = pinSourceDb(db), current = pinned.db
          const settings = createSettingsRepository(current.drizzle)
          const cursorValue = settings.findByOption(VIDEO_DIMENSIONS_REPROBE_SETTING)?.value
          if (cursorValue === 'done') return
          const cursor = Number(cursorValue) || 0
          const rows = current.sqlite.prepare(NEXT_VIDEOS_SQL).all(cursor, BATCH) as VideoRow[]
          if (!rows.length) {
            settings.upsertByOption(VIDEO_DIMENSIONS_REPROBE_SETTING, 'done')
            return
          }
          let changed = false
          for (const row of rows) {
            if (disposed || aborted) return
            const result = await trackBackgroundWork(
              'videoDimensions',
              () => reprobeVideoDimensions(current, row, options.probe),
              (status) => status !== 'missing',
            )
            pinned.assertCurrent()
            if (result === 'updated') changed = true
            settings.upsertByOption(VIDEO_DIMENSIONS_REPROBE_SETTING, String(row.id))
          }
          if (changed) invalidateMediaDerivedCaches()
        } finally { running = false }
      })
    },
    dispose() { disposed = true; unsubscribe() },
  }
}
