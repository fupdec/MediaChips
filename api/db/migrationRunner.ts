import { runDrizzleMigrations, resetSqliteDatabase, latestMigrationStamp } from './drizzleMigrations'
import { snapshotBeforeMigrations } from './preMigrationSnapshot'
import { runPostMigrations, type PostMigrationOptions } from './postMigrations'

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

export async function bootstrapDatabase(dbPath: string) {
  keepCopyBeforeUpgrade(dbPath)
  runDrizzleMigrations(dbPath)
  runPostMigrations(dbPath)
}

export async function resetDatabaseAndRunMigrations(
  dbPath: string,
  options: PostMigrationOptions = {},
) {
  resetSqliteDatabase(dbPath)
  runDrizzleMigrations(dbPath)
  runPostMigrations(dbPath, options)
}

