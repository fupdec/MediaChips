/**
 * @vitest-environment node
 */
import Database from 'better-sqlite3'
import { describe, expect, it } from 'vitest'
import {
  buildMediaPathUnderFolderSql,
  buildMediaTagArrayJoinResult,
  buildMediaTagArrayFilterClause,
} from './mediaTagFilterSql'

describe('buildMediaPathUnderFolderSql', () => {
  it('normalizes separators for path prefix matching', () => {
    const sql = buildMediaPathUnderFolderSql('media.path', 'fp.path')
    expect(sql).toContain("REPLACE(media.path, '\\', '/')")
    expect(sql).toContain("RTRIM(REPLACE(fp.path, '\\', '/'), '/')")
  })

  it('matches folder prefixes literally, like isMediaPathUnderFolder', () => {
    const db = new Database(':memory:')
    try {
      const sql = buildMediaPathUnderFolderSql(':media', ':folder')
      const under = db.prepare(`SELECT ${sql} AS under`)
      const check = (media: string, folder: string) => (under.get({media, folder}) as {under: number}).under
      expect(check('/Videos/my_stuff/a.mp4', '/Videos/my_stuff')).toBe(1)
      expect(check('/Videos/myXstuff/a.mp4', '/Videos/my_stuff')).toBe(0)
      expect(check('/Videos/100%/a.mp4', '/Videos/100%')).toBe(1)
      expect(check('/Videos/100 percent/a.mp4', '/Videos/100%')).toBe(0)
      expect(check('C:\\Videos\\Clips\\a.mp4', 'c:/videos/clips/')).toBe(1)
      expect(check('/Videos/ClipsMore/a.mp4', '/Videos/Clips')).toBe(0)
      expect(check('/Videos/a.mp4', '')).toBe(0)
    } finally {
      db.close()
    }
  })
})

describe('buildMediaTagArrayJoinResult', () => {
  const nextParam = (() => {
    let index = 0
    return (value: unknown) => {
      const key = `:p${index}`
      index += 1
      void value
      return key
    }
  })()

  it('includes folder inheritance for in-filter without media×folders cross join', () => {
    const result = buildMediaTagArrayJoinResult(
      {cond: 'in', val: [7]},
      'tf0',
      ':meta',
      nextParam,
    )

    expect(typeof result).toBe('string')
    const sql = String(result)
    expect(sql).toContain('tagsInMedia')
    expect(sql).toContain('FROM tagsInFolders tif')
    expect(sql).toContain('INNER JOIN folderPaths fp ON fp.id = tif.folderId')
    expect(sql).toContain('media.mediaTypeId = :mediaTypeId')
    expect(sql).toContain('UNION')
    expect(sql).not.toMatch(/FROM media\s+INNER JOIN folderPaths/)
  })

  it('builds not in as anti-join over direct and inherited tags', () => {
    const result = buildMediaTagArrayJoinResult(
      {cond: 'not in', val: [1, 2]},
      'tf0',
      ':meta',
      (() => {
        let index = 0
        return (value: unknown) => {
          const key = `:n${index}`
          index += 1
          void value
          return key
        }
      })(),
    )

    expect(result).toEqual(expect.objectContaining({
      where: 'tf0.mediaId IS NULL',
    }))
    expect((result as {join: string}).join).toContain('tagsInFolders')
  })
})

describe('buildMediaTagArrayFilterClause', () => {
  it('requires all tags via direct or folder inheritance for in all', () => {
    let index = 0
    const nextParam = (value: unknown) => {
      const key = `:c${index}`
      index += 1
      void value
      return key
    }

    const clause = buildMediaTagArrayFilterClause(':meta', {
      cond: 'in all',
      val: [3, 4],
    }, nextParam)

    expect(clause).toContain('HAVING COUNT(DISTINCT tagId)')
    expect(clause).toContain('FROM tagsInFolders tif')
    expect(clause).toContain('media.mediaTypeId = :mediaTypeId')
    expect(clause).toContain('UNION')
  })
})
