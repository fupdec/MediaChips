import {describe, expect, it} from 'vitest'
import {findHeavyTaskConflict, HEAVY_TASK_KINDS, heavyTasksConflict, isHeavyTaskKind} from './heavyTaskConflict'

describe('heavyTasksConflict', () => {
  it('blocks a second task of the same kind, even without groups', () => {
    expect(heavyTasksConflict('markClipsExport', 'markClipsExport')).toBe(true)
    expect(heavyTasksConflict('backfill:mediaCreated', 'backfill:mediaCreated')).toBe(true)
  })

  it('lets an exclusive task conflict with every other kind', () => {
    for (const kind of HEAVY_TASK_KINDS) {
      expect(heavyTasksConflict('libraryReset', kind)).toBe(true)
      expect(heavyTasksConflict(kind, 'libraryReset')).toBe(true)
    }
  })

  it('blocks tasks sharing a group', () => {
    expect(heavyTasksConflict('mediaAdding', 'videoImages')).toBe(true)
    expect(heavyTasksConflict('moving', 'backfill:fingerprint')).toBe(true)
    expect(heavyTasksConflict('faceDetection', 'backfill:clipEmbedding')).toBe(true)
    expect(heavyTasksConflict('findMissing', 'moving')).toBe(true)
    expect(heavyTasksConflict('scraperBatch', 'parseLibraryTags')).toBe(true)
    expect(heavyTasksConflict('backfill:fingerprint', 'backfill:videoCodec')).toBe(true)
    expect(heavyTasksConflict('libraryHealthFix', 'faceDetection')).toBe(true)
  })

  it('allows tasks on different resources', () => {
    expect(heavyTasksConflict('videoImages', 'scraperBatch')).toBe(false)
    expect(heavyTasksConflict('faceDetection', 'backfill:videoCodec')).toBe(false)
    expect(heavyTasksConflict('markClipsExport', 'mediaAdding')).toBe(false)
    expect(heavyTasksConflict('libraryHealthFix', 'scraperBatch')).toBe(false)
    expect(heavyTasksConflict('backfill:mediaCreated', 'backfill:fingerprint')).toBe(false)
  })

  it('is symmetric', () => {
    for (const a of HEAVY_TASK_KINDS) {
      for (const b of HEAVY_TASK_KINDS) expect(heavyTasksConflict(a, b)).toBe(heavyTasksConflict(b, a))
    }
  })
})

describe('findHeavyTaskConflict', () => {
  it('returns the first blocking running kind', () => {
    expect(findHeavyTaskConflict(['scraperBatch', 'videoImages'], 'mediaAdding')).toBe('videoImages')
    expect(findHeavyTaskConflict(['scraperBatch'], 'mediaAdding')).toBeNull()
    expect(findHeavyTaskConflict([], 'libraryReset')).toBeNull()
  })
})

describe('isHeavyTaskKind', () => {
  it('accepts known kinds only', () => {
    expect(isHeavyTaskKind('videoImages')).toBe(true)
    expect(isHeavyTaskKind('backfill:fingerprint')).toBe(true)
    expect(isHeavyTaskKind('toString')).toBe(false)
    expect(isHeavyTaskKind(42)).toBe(false)
  })
})

describe('libraryBackup', () => {
  it('runs one at a time and never during a reset, but next to imports and processing', () => {
    expect(heavyTasksConflict('libraryBackup', 'libraryBackup')).toBe(true)
    expect(heavyTasksConflict('libraryBackup', 'libraryReset')).toBe(true)
    expect(heavyTasksConflict('libraryBackup', 'mediaAdding')).toBe(false)
    expect(heavyTasksConflict('libraryBackup', 'faceDetection')).toBe(false)
  })
})
