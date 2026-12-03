import type {BackupEntry} from '@/types/settings'

const fileNames = new Intl.Collator(undefined, {numeric: true, sensitivity: 'base'})

export function backupFileName(backup: BackupEntry): string {
  return backup.name || backup.path?.split(/[\\/]/).pop() || backup.date
}

/**
 * Manual backups are named by their ISO time with ':' replaced by '-'; automatic copies carry
 * their time separately and sort by it written the same way, so both kinds sort by time together.
 */
function backupSortKey(backup: BackupEntry): string {
  return backup.createdAt ? backup.createdAt.replace(/:/g, '-') : backupFileName(backup)
}

export function compareBackupFileNames(a: BackupEntry, b: BackupEntry): number {
  const left = backupSortKey(a)
  const right = backupSortKey(b)
  return fileNames.compare(left, right) || left.localeCompare(right)
}
