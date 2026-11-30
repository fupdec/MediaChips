import type { ApiDb } from '../types/db'
import { queryAll, queryGet } from '../db/utils/rawQuery'
import { MEDIA_NOT_IN_TRASH_SQL } from '../../shared/mediaTrash'
import { getHomeMediaByIds } from './homeMedia'

export interface YearRecapTag {
  id: number
  name: string
  color: string | null
  metaId: number | null
  count: number
}

export interface YearRecap {
  year: number
  /** Years that have any activity, newest first (for the year picker). */
  years: number[]
  added: number
  addedBytes: number
  newTags: number
  /** Files whose last open fell into the year. There is no per-view log, so a re-watch moves the file to its latest year. */
  opened: number
  /** Total length of the opened video/audio files, in seconds. */
  openedSeconds: number
  openedByMonth: number[]
  addedByMonth: number[]
  /** 1..12 or null when nothing was opened. */
  busiestMonth: number | null
  busiestDay: {day: string; count: number} | null
  topTags: YearRecapTag[]
  topMedia: unknown[]
}

const MONTHS = 12
/** The UI shows as many of these as fit the widget width in one row. */
const TOP_MEDIA_LIMIT = 12

export function resolveRecapYear(raw: unknown, now = new Date()): number {
  const value = Math.floor(Number(raw))
  const current = now.getFullYear()
  return Number.isFinite(value) && value >= 1990 && value <= current ? value : current
}

/** Index (0-based) of the maximum value, or -1 when every value is 0. */
export function busiestIndex(values: number[]): number {
  let best = -1
  let max = 0
  values.forEach((value, index) => {
    if (value > max) {
      max = value
      best = index
    }
  })
  return best
}

function monthlyCounts(db: ApiDb, column: 'viewedAt' | 'createdAt', year: number): number[] {
  const rows = queryAll<{month: string; count: number}>(db, `SELECT strftime('%m', media.${column}, 'localtime') AS month,
      COUNT(*) AS count
    FROM media
    WHERE ${MEDIA_NOT_IN_TRASH_SQL}
      AND media.${column} IS NOT NULL
      AND strftime('%Y', media.${column}, 'localtime') = :year
    GROUP BY month`, {year: String(year)})
  const result = Array<number>(MONTHS).fill(0)
  for (const row of rows) {
    const index = Number(row.month) - 1
    if (index >= 0 && index < MONTHS) result[index] = Number(row.count) || 0
  }
  return result
}

export async function getYearRecap(db: ApiDb, yearInput?: unknown): Promise<YearRecap> {
  const year = resolveRecapYear(yearInput)
  const yearText = String(year)

  const yearRows = queryAll<{year: string}>(db, `SELECT DISTINCT strftime('%Y', media.createdAt, 'localtime') AS year
    FROM media WHERE ${MEDIA_NOT_IN_TRASH_SQL} AND media.createdAt IS NOT NULL
    UNION
    SELECT DISTINCT strftime('%Y', media.viewedAt, 'localtime') AS year
    FROM media WHERE ${MEDIA_NOT_IN_TRASH_SQL} AND media.viewedAt IS NOT NULL`)
  const years = [...new Set(yearRows.map((row) => Number(row.year)).filter((y) => Number.isInteger(y) && y > 1990))]
    .sort((a, b) => b - a)

  const addedByMonth = monthlyCounts(db, 'createdAt', year)
  const openedByMonth = monthlyCounts(db, 'viewedAt', year)

  const addedRow = queryGet<{bytes: number | null}>(db, `SELECT COALESCE(SUM(media.filesize), 0) AS bytes
    FROM media
    WHERE ${MEDIA_NOT_IN_TRASH_SQL}
      AND strftime('%Y', media.createdAt, 'localtime') = :year`, {year: yearText})

  const durationRow = queryGet<{seconds: number | null}>(db, `SELECT COALESCE(SUM(videoMetadata.duration), 0) AS seconds
    FROM media
    JOIN videoMetadata ON videoMetadata.mediaId = media.id
    WHERE ${MEDIA_NOT_IN_TRASH_SQL}
      AND strftime('%Y', media.viewedAt, 'localtime') = :year`, {year: yearText})

  const newTagsRow = queryGet<{count: number}>(db, `SELECT COUNT(*) AS count FROM tags
    WHERE (tags.deletedAt IS NULL OR tags.deletedAt = '')
      AND strftime('%Y', tags.createdAt, 'localtime') = :year`, {year: yearText})

  const busiestDayRow = queryGet<{day: string; count: number}>(db, `SELECT strftime('%Y-%m-%d', media.viewedAt, 'localtime') AS day,
      COUNT(*) AS count
    FROM media
    WHERE ${MEDIA_NOT_IN_TRASH_SQL}
      AND strftime('%Y', media.viewedAt, 'localtime') = :year
    GROUP BY day
    ORDER BY count DESC, day ASC
    LIMIT 1`, {year: yearText})

  const topTags = queryAll<YearRecapTag>(db, `SELECT tags.id AS id, tags.name AS name, tags.color AS color, tags.metaId AS metaId,
      COUNT(DISTINCT media.id) AS count
    FROM media
    JOIN tagsInMedia ON tagsInMedia.mediaId = media.id
    JOIN tags ON tags.id = tagsInMedia.tagId
    WHERE ${MEDIA_NOT_IN_TRASH_SQL}
      AND (tags.deletedAt IS NULL OR tags.deletedAt = '')
      AND strftime('%Y', media.viewedAt, 'localtime') = :year
    GROUP BY tags.id
    ORDER BY count DESC, tags.name ASC
    LIMIT 10`, {year: yearText}).map((row) => ({...row, count: Number(row.count) || 0}))

  const topMediaIds = queryAll<{id: number}>(db, `SELECT media.id AS id FROM media
    WHERE ${MEDIA_NOT_IN_TRASH_SQL}
      AND strftime('%Y', media.viewedAt, 'localtime') = :year
    ORDER BY COALESCE(media.views, 0) DESC, COALESCE(media.rating, 0) DESC, media.viewedAt DESC
    LIMIT :limit`, {year: yearText, limit: TOP_MEDIA_LIMIT})

  const busiestMonthIndex = busiestIndex(openedByMonth)

  return {
    year,
    years,
    added: addedByMonth.reduce((sum, n) => sum + n, 0),
    addedBytes: Number(addedRow?.bytes) || 0,
    newTags: Number(newTagsRow?.count) || 0,
    opened: openedByMonth.reduce((sum, n) => sum + n, 0),
    openedSeconds: Number(durationRow?.seconds) || 0,
    openedByMonth,
    addedByMonth,
    busiestMonth: busiestMonthIndex >= 0 ? busiestMonthIndex + 1 : null,
    busiestDay: busiestDayRow && Number(busiestDayRow.count) > 0
      ? {day: busiestDayRow.day, count: Number(busiestDayRow.count)}
      : null,
    topTags,
    topMedia: await getHomeMediaByIds(db, topMediaIds.map((row) => row.id)),
  }
}
