/**
 * @vitest-environment node
 */
import fs from 'fs'
import {afterEach, describe, expect, it} from 'vitest'
import type Database from 'better-sqlite3'
import {createTestDb} from '../db/testUtils/createTestDb'
import {busiestIndex, getYearRecap, resolveRecapYear} from './homeYearRecap'
import type {ApiDb} from '../types/db'

describe('recap helpers', () => {
  it('finds the busiest index', () => {
    expect(busiestIndex([0, 3, 1, 3])).toBe(1)
    expect(busiestIndex([0, 0])).toBe(-1)
  })

  it('clamps the year to a sane range', () => {
    const now = new Date(2026, 5, 1)
    expect(resolveRecapYear('2025', now)).toBe(2025)
    expect(resolveRecapYear('abc', now)).toBe(2026)
    expect(resolveRecapYear(2999, now)).toBe(2026)
    expect(resolveRecapYear(1800, now)).toBe(2026)
  })
})

describe('getYearRecap', () => {
  let dbPath = ''
  let sqlite: Database.Database | null = null

  afterEach(() => {
    sqlite?.close()
    sqlite = null
    if (dbPath) fs.rmSync(dbPath, {force: true})
  })

  it('aggregates one year of activity and ignores other years and trash', async () => {
    const created = createTestDb('year-recap')
    sqlite = created.sqlite
    dbPath = created.dbPath
    const insert = sqlite.prepare(`
      INSERT INTO media (id, path, name, basename, ext, filesize, views, rating, viewedAt, createdAt, updatedAt, deletedAt)
      VALUES (@id, @path, @id, @id, 'mp4', @filesize, @views, 0, @viewedAt, @createdAt, @createdAt, @deletedAt)
    `)
    const row = (id: number, o: Record<string, unknown>) => insert.run({
      id, path: `/v/${id}.mp4`, filesize: 100, views: 1, viewedAt: null,
      createdAt: '2025-01-10T12:00:00', deletedAt: null, ...o,
    })
    row(1, {viewedAt: '2025-03-14T12:00:00', views: 5, createdAt: '2025-03-01T12:00:00'})
    row(2, {viewedAt: '2025-03-14T13:00:00', views: 2})
    row(3, {viewedAt: '2025-07-02T12:00:00', views: 9})
    row(4, {viewedAt: '2024-05-02T12:00:00'})                         // other year
    row(5, {viewedAt: '2025-03-20T12:00:00', deletedAt: '2025-04-01'}) // trashed
    sqlite.prepare('INSERT INTO videoMetadata (mediaId, duration) VALUES (?, ?)').run(1, 600)
    sqlite.prepare('INSERT INTO videoMetadata (mediaId, duration) VALUES (?, ?)').run(3, 1800)

    const db = {sqlite, drizzle: {}, path: dbPath} as unknown as ApiDb
    const recap = await getYearRecap(db, 2025)

    expect(recap.year).toBe(2025)
    expect(recap.years).toContain(2024)
    expect(recap.opened).toBe(3)
    expect(recap.openedSeconds).toBe(2400)
    expect(recap.busiestMonth).toBe(3)
    expect(recap.busiestDay).toEqual({day: '2025-03-14', count: 2})
    expect(recap.openedByMonth[2]).toBe(2)
    expect(recap.openedByMonth[6]).toBe(1)
    expect(recap.added).toBe(4)
    expect(recap.topMedia.map((item) => (item as {id: number}).id)).toEqual([3, 1, 2])
  })
})
