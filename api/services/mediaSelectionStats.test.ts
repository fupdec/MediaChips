/** @vitest-environment node */
import Database from 'better-sqlite3'
import {describe, expect, it} from 'vitest'
import {getMediaSelectionStats} from './mediaSelectionStats'

describe('selection statistics', () => {
  it('counts only selected existing IDs, once, across SQL batches', () => {
    const sqlite = new Database(':memory:')
    try {
      sqlite.exec('CREATE TABLE media (id INTEGER PRIMARY KEY, filesize INTEGER); CREATE TABLE verifiedMediaCopies (mediaId INTEGER, path TEXT)')
      const insert = sqlite.prepare('INSERT INTO media VALUES (?, ?)')
      sqlite.transaction(() => {
        for (let id = 1; id <= 1200; id++) insert.run(id, id === 1200 ? null : id)
      })()
      const ids = Array.from({length: 1200}, (_, i) => i + 1)
      expect(getMediaSelectionStats({sqlite}, [...ids, 1, 500, 9999])).toEqual({
        count: 1200, filesize: 1199 * 1200 / 2, missing: 1, unknownSize: 1, multiCopyCards: 0, multiCopyRemotePrefixes: [],
      })
      expect(getMediaSelectionStats({sqlite}, [2, 4, 9999])).toEqual({count: 2, filesize: 6, missing: 1, unknownSize: 0, multiCopyCards: 0, multiCopyRemotePrefixes: []})
      expect(getMediaSelectionStats({sqlite}, [])).toEqual({count: 0, filesize: 0, missing: 0, unknownSize: 0, multiCopyCards: 0, multiCopyRemotePrefixes: []})
    } finally {
      sqlite.close()
    }
  })

  it('reports selected cards that hold several copies and their remote sources', () => {
    const sqlite = new Database(':memory:')
    try {
      sqlite.exec(`CREATE TABLE media (id INTEGER PRIMARY KEY, filesize INTEGER);
        CREATE TABLE verifiedMediaCopies (mediaId INTEGER, path TEXT);
        INSERT INTO media VALUES (1, 10), (2, 10), (3, 10), (4, 10);
        INSERT INTO verifiedMediaCopies VALUES (1, 'gdrive://a'), (1, '/local/a.mp4'), (2, 'gdrive://b'),
          (3, 'nas://c1/c.mp4'), (3, '/local/c.mp4'), (4, '/x/d.mp4'), (4, '/y/d.mp4')`)
      expect(getMediaSelectionStats({sqlite}, [1, 2])).toMatchObject({multiCopyCards: 1, multiCopyRemotePrefixes: ['gdrive://']})
      expect(getMediaSelectionStats({sqlite}, [1, 2, 3, 4])).toMatchObject({multiCopyCards: 3, multiCopyRemotePrefixes: ['gdrive://', 'nas://c1']})
      expect(getMediaSelectionStats({sqlite}, [2])).toMatchObject({multiCopyCards: 0, multiCopyRemotePrefixes: []})
    } finally {
      sqlite.close()
    }
  })
})
