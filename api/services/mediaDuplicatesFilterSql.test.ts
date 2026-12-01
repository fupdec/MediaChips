import {describe, expect, it} from 'vitest'
import {
  buildDuplicateMatchClauses,
  buildDuplicateValuesSubquery,
  isSceneDuplicatesMode,
  resolveDuplicateColumn,
} from './mediaDuplicatesFilterSql'

describe('mediaDuplicatesFilterSql', () => {
  it('maps duplicates_by aliases to columns', () => {
    expect(resolveDuplicateColumn('path')).toBe('path')
    expect(resolveDuplicateColumn('fingerprint')).toBe('oshash')
    expect(resolveDuplicateColumn('visual')).toBe('visualHash')
    expect(resolveDuplicateColumn('contentHash')).toBe('contentHash')
    expect(resolveDuplicateColumn('other')).toBe('filesize')
  })

  it('builds distinct duplicate-value subquery', () => {
    const sql = buildDuplicateValuesSubquery('oshash', '', 'media.mediaTypeId = :mediaTypeId')
    expect(sql).toContain('SELECT DISTINCT media.id AS id, media.oshash AS dupVal')
    expect(sql).toContain('HAVING COUNT(*) > 1')
  })

  it('builds match clauses for filesize and hash columns', () => {
    expect(buildDuplicateMatchClauses('filesize', 'SELECT 1')).toEqual([
      'media.filesize > 0',
      'media.filesize IN (SELECT 1)',
    ])
    expect(buildDuplicateMatchClauses('path', 'SELECT 1')[0]).toContain('media.path IS NOT NULL')
  })

  it('groups by the matched scene id instead of a media column', () => {
    expect(isSceneDuplicatesMode('scene')).toBe(true)
    expect(isSceneDuplicatesMode('filesize')).toBe(false)

    const sql = buildDuplicateValuesSubquery('scene', '', 'media.mediaTypeId = :mediaTypeId')
    expect(sql).toContain('sceneIdentifications')
    expect(sql).toContain("si.status = 'matched'")
    expect(sql).toContain('HAVING COUNT(*) > 1')

    const clauses = buildDuplicateMatchClauses('scene', 'SELECT 1')
    expect(clauses).toHaveLength(2)
    expect(clauses[1]).toContain('IN (SELECT 1)')
  })
})
