import { runDrizzleMigrations, resetSqliteDatabase, latestMigrationStamp } from './drizzleMigrations'
import { snapshotBeforeMigrations } from './preMigrationSnapshot'
import { runPostMigrations, type PostMigrationOptions } from './postMigrations'
import { compactOnOpen } from '../services/libraryCompaction'

/** A failed copy must not keep the library closed: it only means there is no extra way back. */
function keepCopyBeforeUpgrade(dbPath: string) {
  try {
    const result = snapshotBeforeMigrations(dbPath, {latestStamp: latestMigrationStamp()})
    if (result.status === 'created') console.log('\x1b[36m%s\x1b[0m', `💾 Saved a copy of the library before upgrading: ${result.file}`)
    else if (result.reason === 'low-disk-space') console.warn('⚠️ Not enough free disk space to keep a copy of the library before upgrading')
  } catch (error) {
    console.warn('⚠️ Could not keep a copy of the library before upgrading:', error instanceof Error ? error.message : String(error))
  }
}

const MB = 1024 * 1024

/**
 * Gives back space that cleanups freed (old copy-check history, emptied trash) while nothing
 * uses the library yet. A failure only means the file stays as large as it was.
 */
function compactIfMostlyEmpty(dbPath: string) {
  try {
    const outcome = compactOnOpen(dbPath)
    if (outcome.status === 'compacted') {
      const {before, after} = outcome.result
      console.log('\x1b[36m%s\x1b[0m', `🧹 Compacted the library database: ${Math.round(before.bytes / MB)} MB → ${Math.round(after.bytes / MB)} MB`)
    } else if (outcome.reason === 'low-disk-space') {
      console.warn('⚠️ Not enough free disk space to compact the library database')
    }
  } catch (error) {
    console.warn('⚠️ Could not compact the library database:', error instanceof Error ? error.message : String(error))
  }
}

export async function bootstrapDatabase(dbPath: string) {
  keepCopyBeforeUpgrade(dbPath)
  runDrizzleMigrations(dbPath)
  runPostMigrations(dbPath)
  compactIfMostlyEmpty(dbPath)
}

export async function resetDatabaseAndRunMigrations(
  dbPath: string,
  options: PostMigrationOptions = {},
) {
  resetSqliteDatabase(dbPath)
  runDrizzleMigrations(dbPath)
  runPostMigrations(dbPath, options)
}

