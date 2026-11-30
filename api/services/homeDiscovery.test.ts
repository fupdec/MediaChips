/**
 * @vitest-environment node
 */
import fs from 'fs'
import {afterEach, describe, expect, it} from 'vitest'
import type Database from 'better-sqlite3'
import {createTestDb} from '../db/testUtils/createTestDb'
import {getRediscoverMedia} from './homeDiscovery'
import type {ApiDb} from '../types/db'

const DAY = 24 * 3600 * 1000
const iso = (daysAgo: number) => new Date(Date.now() - daysAgo * DAY).toISOString()

describe('home discovery queries', () => {
  let dbPath = ''
  let sqlite: Database.Database | null = null

  afterEach(() => {
    sqlite?.close()
    sqlite = null
    if (dbPath) fs.rmSync(dbPath, {force: true})
  })

  function setup() {
    const created = createTestDb('home-discovery')
    sqlite = created.sqlite
    dbPath = created.dbPath
    const now = iso(0)
    const media = sqlite.prepare(`
      INSERT INTO media (id, path, name, basename, ext, rating, favorite, viewedAt, createdAt, updatedAt, deletedAt)
      VALUES (@id, @path, @id, @id, 'mp4', @rating, @favorite, @viewedAt, @createdAt, '${now}', @deletedAt)
    `)
    const row = (id: number, o: Record<string, unknown>) => media.run({
      id,
      path: `/v/${id}.mp4`,
      rating: 0,
      favorite: 0,
      viewedAt: null,
      createdAt: iso(400),
      deletedAt: null,
      ...o,
    })
    row(1, {rating: 5})                                 // forgotten, never opened -> yes
    row(2, {favorite: 1, viewedAt: iso(200)})           // forgotten favorite -> yes
    row(3, {rating: 5, viewedAt: iso(5)})               // opened recently -> no
    row(4, {rating: 5, createdAt: iso(2)})              // brand new -> no
    row(5, {rating: 2})                                 // not rated high enough -> no
    row(6, {rating: 5, deletedAt: iso(1)})              // in trash -> no
    const db = {sqlite, drizzle: {}, path: dbPath} as ApiDb
    return {sqlite, db}
  }

  it('rediscover returns only old, unopened, well-rated files', async () => {
    const {db} = setup()
    const items = await getRediscoverMedia(db, 12)
    expect(items.map((item) => item.id).sort()).toEqual([1, 2])
  })
})
