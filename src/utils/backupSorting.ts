import type {BackupEntry} from '@/types/settings'

const fileNames = new Intl.Collator(undefined, {numeric: true, sensitivity: 'base'})

export function backupFileName(backup: BackupEntry): string {
  return backup.name || backup.path?.split(/[\\/]/).pop() || backup.date
}

/**
 * When a backup was made, in ms. The server sends `createdAt`; older servers did not, so the
 * name is read too: current names start with the UTC time (`2026-12-03T06-16-09.106Z-…`),
 * older ones with the local time (`2026.08.29 23-02-42`).
 */
export function backupTime(backup: BackupEntry): number | null {
  if (backup.createdAt) {
    const time = Date.parse(backup.createdAt)
    if (Number.isFinite(time)) return time
  }
  const name = backupFileName(backup)
  const iso = /^(\d{4}-\d{2}-\d{2})T(\d{2})-(\d{2})-(\d{2})(?:\.(\d{3}))?Z?/.exec(name)
  if (iso) {
    const time = Date.parse(`${iso[1]}T${iso[2]}:${iso[3]}:${iso[4]}.${iso[5] ?? '000'}Z`)
    if (Number.isFinite(time)) return time
  }
  const legacy = /^(\d{4})\.(\d{2})\.(\d{2}) (\d{2})-(\d{2})-(\d{2})/.exec(name)
  if (legacy) {
    const [year, month, day, hours, minutes, seconds] = legacy.slice(1).map(Number)
    const time = new Date(year, month - 1, day, hours, minutes, seconds).getTime()
    if (Number.isFinite(time)) return time
  }
  return null
}

/** Oldest first. Backups with a known time sort by it; the rest by file name, after them. */
export function compareBackupFileNames(a: BackupEntry, b: BackupEntry): number {
  const left = backupTime(a)
  const right = backupTime(b)
  if (left !== null && right !== null && left !== right) return left - right
  if (left !== null && right === null) return -1
  if (left === null && right !== null) return 1
  const leftName = backupFileName(a)
  const rightName = backupFileName(b)
  return fileNames.compare(leftName, rightName) || leftName.localeCompare(rightName)
}

const RELATIVE_UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ['year', 365 * 24 * 3600_000],
  ['month', 30 * 24 * 3600_000],
  ['week', 7 * 24 * 3600_000],
  ['day', 24 * 3600_000],
  ['hour', 3600_000],
  ['minute', 60_000],
]

/** "5 minutes ago", "yesterday", "3 weeks ago"; under a minute it is "now". */
export function formatBackupAge(time: number, now: number, locale: string): string {
  const format = new Intl.RelativeTimeFormat(locale, {numeric: 'auto'})
  const elapsed = Math.max(0, now - time)
  for (const [unit, size] of RELATIVE_UNITS) {
    if (elapsed >= size) return format.format(-Math.floor(elapsed / size), unit)
  }
  return format.format(0, 'second')
}

/** The exact date and time, e.g. "3 Dec 2026, 09:16". */
export function formatBackupExactTime(time: number, locale: string): string {
  return new Intl.DateTimeFormat(locale, {dateStyle: 'medium', timeStyle: 'short'}).format(time)
}
