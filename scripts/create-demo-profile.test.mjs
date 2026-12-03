import fs from 'node:fs'
import path from 'node:path'
import {createRequire} from 'node:module'
import {describe, expect, it} from 'vitest'
import {createDemoProfile} from './create-demo-profile.mjs'

const require = createRequire(import.meta.url)

describe('synthetic website demo', () => {
  it('creates a separate playable library with matching thumbnails and metadata', async () => {
    const profile = await createDemoProfile()
    const Database = require('better-sqlite3')
    const library = path.join(profile, 'app_storage', 'demo')
    const db = new Database(path.join(library, 'db.sqlite'), {readonly: true})
    try {
      const rows = db.prepare('SELECT media.*, mediaTypes.type FROM media JOIN mediaTypes ON media.mediaTypeId = mediaTypes.id').all()
      expect(rows).toHaveLength(32)
      expect(rows.filter(row => row.type === 'video')).toHaveLength(8)
      for (const row of rows) {
        expect(row.path.startsWith(profile + path.sep)).toBe(true)
        expect(fs.statSync(row.path).size).toBeGreaterThan(100)
        const folder = row.type === 'video' ? 'videos' : 'images'
        expect(fs.existsSync(path.join(library, 'media', folder, 'thumbs', `${row.id}.jpg`))).toBe(true)
      }
      expect(db.prepare('SELECT COUNT(*) AS count FROM tagsInMedia').get().count).toBe(32)
      expect(db.prepare('SELECT COUNT(*) AS count FROM marks').get().count).toBe(8)
      expect(db.prepare('SELECT COUNT(*) AS count FROM mediaInPlaylists').get().count).toBeGreaterThan(0)
      expect(db.prepare("SELECT value FROM settings WHERE option = 'onboardingCompleted'").get().value).toBe('1')
      expect(db.prepare("SELECT value FROM settings WHERE option = 'count_number_of_views'").get().value).toBe('0')
    } finally {
      db.close()
      fs.rmSync(profile, {recursive: true, force: true})
    }
  }, 60_000)
})
