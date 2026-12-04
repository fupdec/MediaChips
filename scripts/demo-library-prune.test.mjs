import Database from 'better-sqlite3'
import {describe, expect, it} from 'vitest'
import {applyDemoSettings, isUnderDemoRoots, normalizeDemoRoots, pruneDemoLibrary} from './demo-library-prune.mjs'

function library() {
  const db = new Database(':memory:')
  db.exec(`
    CREATE TABLE media (id INTEGER PRIMARY KEY, path TEXT);
    CREATE TABLE meta (id INTEGER PRIMARY KEY, name TEXT, type TEXT);
    CREATE TABLE metaInMediaTypes (metaId INTEGER, mediaTypeId INTEGER);
    CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT, metaId INTEGER);
    CREATE TABLE tagsInMedia (mediaId INTEGER, tagId INTEGER);
    CREATE TABLE valuesInTags (tagId INTEGER, metaId INTEGER, value TEXT);
    CREATE TABLE tagsInTags (tagId INTEGER REFERENCES tags(id) ON DELETE CASCADE, parentTagId INTEGER REFERENCES tags(id) ON DELETE CASCADE);
    CREATE TABLE marks (id INTEGER PRIMARY KEY, mediaId INTEGER REFERENCES media(id) ON DELETE CASCADE, tagId INTEGER REFERENCES tags(id) ON DELETE CASCADE);
    CREATE TABLE imageMetadata (mediaId INTEGER, width INTEGER);
    CREATE TABLE faces (id INTEGER PRIMARY KEY, mediaId INTEGER, tagId INTEGER);
    CREATE TABLE filterRows (id INTEGER PRIMARY KEY, param TEXT, val TEXT);
    CREATE TABLE savedFilters (id INTEGER PRIMARY KEY, name TEXT);
    CREATE TABLE filterRowsInSavedFilters (filterId INTEGER REFERENCES savedFilters(id) ON DELETE CASCADE, rowId INTEGER REFERENCES filterRows(id) ON DELETE CASCADE);
    CREATE TABLE playlists (id INTEGER PRIMARY KEY, name TEXT);
    CREATE TABLE mediaInPlaylists (playlistId INTEGER REFERENCES playlists(id) ON DELETE CASCADE, mediaId INTEGER REFERENCES media(id) ON DELETE CASCADE);
    INSERT INTO media VALUES (1, '/home/me/Movies/samples/a.mp4'), (2, '/home/me/Movies/samples-old/b.mp4'),
      (3, '/home/me/Movies/Show/s01e01.mkv'), (4, '/home/me/Pictures/samples/c.jpg');
    INSERT INTO meta VALUES (1, 'Tags', 'array'), (2, 'Cast', 'array'), (3, 'Empty from the start', 'array'), (4, 'Studio', 'array');
    INSERT INTO metaInMediaTypes VALUES (1, 1), (2, 1), (3, 1), (4, 1);
    INSERT INTO tags VALUES (10, 'Nature', 1), (11, 'Character', 2), (12, 'Places', 1), (13, '__mediachips_trash__/1/Old', 1), (14, 'Marker tag', 1), (15, 'Old studio', 4);
    INSERT INTO tagsInMedia VALUES (1, 10), (3, 11), (1, 13);
    INSERT INTO tagsInTags VALUES (10, 12);
    INSERT INTO marks VALUES (1, 4, 14), (2, 3, 11);
    INSERT INTO imageMetadata VALUES (4, 100), (2, 100);
    INSERT INTO faces VALUES (1, 1, 11);
    INSERT INTO valuesInTags VALUES (11, 1, 'Place of birth'), (10, 1, 'kept');
    INSERT INTO filterRows VALUES (1, 'path', '/Show'), (2, 'rating', '4');
    INSERT INTO savedFilters VALUES (1, 'Show'), (2, 'Best');
    INSERT INTO filterRowsInSavedFilters VALUES (1, 1), (2, 2);
    INSERT INTO playlists VALUES (1, 'Season'), (2, 'Samples');
    INSERT INTO mediaInPlaylists VALUES (1, 3), (2, 1);
  `)
  return db
}

describe('normalizeDemoRoots', () => {
  it('expands ~, resolves and drops trailing separators', () => {
    expect(normalizeDemoRoots(' ~/Movies/samples/ ,/data/pics', '/home/me')).toEqual(['/home/me/Movies/samples', '/data/pics'])
    expect(normalizeDemoRoots('')).toEqual([])
  })
})

describe('isUnderDemoRoots', () => {
  it('matches whole folder names only', () => {
    expect(isUnderDemoRoots('/m/samples/a.mp4', ['/m/samples'])).toBe(true)
    expect(isUnderDemoRoots('/m/samples-old/a.mp4', ['/m/samples'])).toBe(false)
  })
})

describe('pruneDemoLibrary', () => {
  it('keeps only media under the roots and the tags they still use', () => {
    const db = library()
    const result = pruneDemoLibrary(db, ['/home/me/Movies/samples', '/home/me/Pictures/samples'])
    expect(db.prepare('SELECT id FROM media ORDER BY id').all().map(r => r.id)).toEqual([1, 4])
    // Nature is used, Places is its parent, Marker tag is used by a marker; trash and orphan tags go.
    expect(db.prepare('SELECT name FROM tags ORDER BY id').all().map(r => r.name)).toEqual(['Nature', 'Places', 'Marker tag'])
    expect(db.prepare('SELECT mediaId FROM imageMetadata').all()).toEqual([{mediaId: 4}])
    expect(db.prepare('SELECT COUNT(*) AS n FROM faces').get().n).toBe(0)
    expect(db.prepare('SELECT COUNT(*) AS n FROM marks').get().n).toBe(1)
    expect(db.prepare('SELECT mediaId, tagId FROM tagsInMedia').all()).toEqual([{mediaId: 1, tagId: 10}])
    expect(db.prepare('SELECT value FROM valuesInTags').all()).toEqual([{value: 'kept'}])
    expect(db.prepare('SELECT name FROM savedFilters').all()).toEqual([{name: 'Best'}])
    expect(db.prepare('SELECT param FROM filterRows').all()).toEqual([{param: 'rating'}])
    expect(db.prepare('SELECT name FROM playlists').all()).toEqual([{name: 'Samples'}])
    // Cast and Studio lost their tags; a category that never had tags is the owner's and stays.
    expect(db.prepare('SELECT name FROM meta ORDER BY id').all().map(r => r.name)).toEqual(['Tags', 'Empty from the start'])
    expect(db.prepare('SELECT metaId FROM metaInMediaTypes ORDER BY metaId').all()).toEqual([{metaId: 1}, {metaId: 3}])
    expect(result).toEqual({media: 2, keptMedia: 2, tags: 3, keptTags: 3, categories: 2})
  })

  it('keeps the default tag category even when the cut empties it', () => {
    const db = library()
    pruneDemoLibrary(db, ['/nowhere'])
    expect(db.prepare('SELECT name FROM meta ORDER BY id').all().map(r => r.name)).toEqual(['Tags', 'Empty from the start'])
    expect(db.prepare('SELECT COUNT(*) AS n FROM tags').get().n).toBe(0)
  })

  it('refuses to run without roots', () => {
    expect(() => pruneDemoLibrary(library(), [])).toThrow()
  })
})

describe('applyDemoSettings', () => {
  it('overrides stored values and adds missing ones', () => {
    const db = new Database(':memory:')
    db.exec(`CREATE TABLE settings (option TEXT PRIMARY KEY, value TEXT, createdAt TEXT, updatedAt TEXT);
      INSERT INTO settings VALUES ('ratingAndFavoriteInCard', '1', 'x', 'x');`)
    applyDemoSettings(db)
    expect(db.prepare("SELECT value FROM settings WHERE option = 'ratingAndFavoriteInCard'").get()).toEqual({value: '0'})
  })
})
