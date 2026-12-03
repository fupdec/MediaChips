/**
 * Automatic snapshots of a library database: names and which ones to keep. A pure module so the
 * policy can be tested without files. Snapshots live in `<library>/backups/auto` next to the
 * pre-upgrade copies, which use another prefix and are never touched here.
 */

export const SNAPSHOT_PREFIX = 'snapshot-'
export const SNAPSHOT_SUFFIX = '.sqlite.gz'

const HOUR = 60 * 60_000
const DAY = 24 * HOUR
const WEEK = 7 * DAY

/** How often a running library gets a snapshot. */
export const SNAPSHOT_INTERVAL_MS = 6 * HOUR
/** A risky operation reuses a snapshot this fresh instead of making another one. */
export const RISK_SNAPSHOT_REUSE_MS = 10 * 60_000
/** Newest snapshots kept whatever their age. */
export const KEPT_RECENT_SNAPSHOTS = 3
export const KEPT_DAILY_SNAPSHOTS = 7
export const KEPT_WEEKLY_SNAPSHOTS = 4

export type SnapshotReason = 'scheduled' | 'purge' | 'merge' | 'restore' | 'reset' | 'import'

export type SnapshotEntry = {name: string; time: number}

const NAME = /^snapshot-(\d{4}-\d{2}-\d{2})T(\d{2})-(\d{2})-(\d{2})-(\d{3})Z-[a-z]+\.sqlite\.gz$/

export function snapshotFileName(date: Date, reason: SnapshotReason): string {
  return `${SNAPSHOT_PREFIX}${date.toISOString().replace(/[:.]/g, '-')}-${reason}${SNAPSHOT_SUFFIX}`
}

/** Null for files this module did not name, so they are never rotated away. */
export function parseSnapshotName(name: string): SnapshotEntry | null {
  const match = NAME.exec(name)
  if (!match) return null
  const time = Date.parse(`${match[1]}T${match[2]}:${match[3]}:${match[4]}.${match[5]}Z`)
  return Number.isFinite(time) ? {name, time} : null
}

export function listSnapshotEntries(names: string[]): SnapshotEntry[] {
  return names.map(parseSnapshotName).filter((entry): entry is SnapshotEntry => entry !== null)
    .sort((a, b) => b.time - a.time)
}

/**
 * Keeps the newest few, then the newest of each of the last 7 days and of each of the last
 * 4 weeks, so a problem noticed late still has a copy from before it.
 */
export function selectSnapshotsToRemove(entries: SnapshotEntry[], now: number): string[] {
  const sorted = [...entries].sort((a, b) => b.time - a.time)
  const keep = new Set(sorted.slice(0, KEPT_RECENT_SNAPSHOTS).map(entry => entry.name))
  const days = new Set<number>()
  const weeks = new Set<number>()
  for (const entry of sorted) {
    const age = Math.max(0, now - entry.time)
    const day = Math.floor(age / DAY)
    if (day < KEPT_DAILY_SNAPSHOTS && !days.has(day)) { days.add(day); keep.add(entry.name) }
    const week = Math.floor(age / WEEK)
    if (week < KEPT_WEEKLY_SNAPSHOTS && !weeks.has(week)) { weeks.add(week); keep.add(entry.name) }
  }
  return sorted.filter(entry => !keep.has(entry.name)).map(entry => entry.name)
}

export function newestSnapshotAge(entries: SnapshotEntry[], now: number): number {
  return entries.length ? now - Math.max(...entries.map(entry => entry.time)) : Infinity
}
