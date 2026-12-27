import Database from 'better-sqlite3'
import {assertSupportedSchema} from './drizzleMigrations'

export function validateLibraryBackup(file: string) {
  const db = new Database(file, {readonly: true, fileMustExist: true})
  try {
    assertSupportedSchema(db)
    if (!db.prepare('SELECT 1 FROM sqlite_master WHERE type = ? AND name = ?').get('table', 'media')
      || db.pragma('integrity_check', {simple: true}) !== 'ok'
      || db.prepare('PRAGMA foreign_key_check').get()) {
      throw new Error('Invalid library database')
    }
  } finally { db.close() }
}
