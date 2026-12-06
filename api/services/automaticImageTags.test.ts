// @vitest-environment node
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {installChangeHistory} from '../db/changeHistory'
import {createSettingsRepository} from '../db/repositories/settings'
import {findSimilarByClip} from './mediaClipEmbeddings'
import {canUseProFeature} from './proAccess'
import {restoreHistory} from './changeHistory'
import {applyAutomaticImageTags, automaticImageTagsSignature, parseAutomaticImageTags, AUTOMATIC_TAG_SOURCE} from './automaticImageTags'
import type {ApiDb} from '../types/db'

vi.mock('./mediaClipEmbeddings', () => ({findSimilarByClip: vi.fn()}))
vi.mock('./proAccess', () => ({canUseProFeature: vi.fn(() => true)}))
vi.mock('./mediaCacheInvalidation', () => ({invalidateMediaDerivedCaches: vi.fn()}))
let fixture: TestDb, db: ApiDb
const config = (value: unknown = {enabled: true, metaIds: [5]}) => createSettingsRepository(db.drizzle).upsertByOption('automaticImageTags', JSON.stringify(value))
const hits = (ids = [2, 3, 4], score = 0.95) => vi.mocked(findSimilarByClip).mockResolvedValue({
  seedId: 1, hasEmbedding: true, seedTileCount: 1, ids: [1, ...ids], hits: ids.map(id => ({id, score, tileIndex: null})),
})
const assigned = () => fixture.sqlite.prepare('SELECT tagId FROM tagsInMedia WHERE mediaId = 1 ORDER BY tagId').all()

beforeEach(() => {
  fixture = createTestDb('automatic-image-tags')
  db = {...fixture, path: fixture.dbPath}
  installChangeHistory(db.sqlite)
  db.sqlite.exec(`
    INSERT INTO mediaTypes(id,type,createdAt,updatedAt) VALUES(1,'image','now','now'),(2,'video','now','now');
    INSERT INTO meta(id,type,name,createdAt,updatedAt) VALUES(5,'array','Content','now','now'),(6,'array','Other','now','now');
    INSERT INTO tags(id,name,metaId,createdAt,updatedAt) VALUES(10,'Forest',5,'now','now'),(11,'Owned',5,'now','now'),(12,'Other',6,'now','now');
    INSERT INTO media(id,path,name,mediaTypeId,createdAt,updatedAt) VALUES
      (1,'/seed.jpg','Seed',1,'now','now'),(2,'/forest.jpg','Forest',1,'now','now'),
      (3,'/garden.jpg','Garden',1,'now','now'),(4,'/trees.jpg','Trees',1,'now','now'),(5,'/other.jpg','Other',1,'now','now');
    INSERT INTO tagsInMedia(mediaId,tagId,metaId) VALUES(1,11,5),(2,10,5),(3,10,5),(4,10,5),(2,12,6),(3,12,6),(4,12,6);
    INSERT INTO mediaClipEmbeddings(mediaId,embedding,dims,model,updatedAt) VALUES(1,x'0000803f',1,'test','now');
  `)
  config()
  hits()
  vi.mocked(canUseProFeature).mockReturnValue(true)
})
afterEach(() => { closeTestDb(fixture); vi.clearAllMocks() })

describe('automatic tags from library examples', () => {
  it('adds only agreed tags in selected categories and journals one undoable operation', async () => {
    expect(await applyAutomaticImageTags(db, 1)).toBe(1)
    expect(assigned()).toEqual([{tagId: 10}, {tagId: 11}])
    const evidence = db.sqlite.prepare('SELECT neighborIds FROM automaticTagAssignments').get()
    expect(evidence).toEqual({neighborIds: '[2,3,4]'})
    const op = db.sqlite.prepare('SELECT operationId FROM changeHistory WHERE source = ?').get(AUTOMATIC_TAG_SOURCE) as {operationId: string}
    expect(op).toBeTruthy()
    restoreHistory(db.sqlite, op.operationId)
    expect(assigned()).toEqual([{tagId: 11}])
    expect(await applyAutomaticImageTags(db, 1)).toBe(0)
    expect(assigned()).toEqual([{tagId: 11}])
  })
  it('is idempotent and never re-adds a removed prediction', async () => {
    await applyAutomaticImageTags(db, 1)
    expect(await applyAutomaticImageTags(db, 1)).toBe(0)
    db.sqlite.exec('DELETE FROM tagsInMedia WHERE mediaId = 1 AND tagId = 10')
    expect(await applyAutomaticImageTags(db, 1)).toBe(0)
    expect(assigned()).toEqual([{tagId: 11}])
  })
  it('does not learn from its own predictions or let those writes change the example revision', async () => {
    const before = automaticImageTagsSignature(db, [5])
    await applyAutomaticImageTags(db, 1)
    expect(automaticImageTagsSignature(db, [5])).toBe(before)
    db.sqlite.exec("INSERT INTO automaticTagAssignments VALUES(4,10,5,'[2,3]','now')")
    db.sqlite.exec('DELETE FROM tagsInMedia WHERE mediaId = 1 AND tagId = 10; DELETE FROM automaticTagAssignments WHERE mediaId = 1')
    expect(await applyAutomaticImageTags(db, 1)).toBe(0)
  })
  it.each([[], [2], [2, 3]].map(ids => [ids]))('requires at least three independent close examples: %j', async (ids) => {
    hits(ids)
    expect(await applyAutomaticImageTags(db, 1)).toBe(0)
  })
  it('skips weak, invalid and conflicting evidence', async () => {
    hits([2, 3, 4], 0.89)
    expect(await applyAutomaticImageTags(db, 1)).toBe(0)
    hits([2, 3, 4], NaN)
    expect(await applyAutomaticImageTags(db, 1)).toBe(0)
    hits([2, 3, 4, 5])
    db.sqlite.exec('INSERT INTO tagsInMedia VALUES(5,11,5)')
    expect(await applyAutomaticImageTags(db, 1)).toBe(0)
  })
  it('does not treat absent labels as negative examples', async () => {
    hits([2, 3, 4, 5])
    expect(await applyAutomaticImageTags(db, 1)).toBe(1)
  })
  it.each([
    "UPDATE media SET name='Forest 001' WHERE id=2; UPDATE media SET name='Forest 002' WHERE id=3",
    "UPDATE media SET visualHash='same' WHERE id IN (2,3)",
    "UPDATE media SET deletedAt='now' WHERE id=3",
    "UPDATE media SET mediaTypeId=2 WHERE id=3",
    "UPDATE tags SET deletedAt='now' WHERE id=10",
    "UPDATE meta SET categoryKind='person' WHERE id=5",
    "UPDATE meta SET type='text' WHERE id=5",
  ])('rejects duplicates, deleted items and unsupported categories: %s', async (sql) => {
    db.sqlite.exec(sql)
    expect(await applyAutomaticImageTags(db, 1)).toBe(0)
  })
  it('does not turn moved automatic tags into human examples', async () => {
    db.sqlite.exec("INSERT INTO automaticTagAssignments VALUES(4,10,6,'[2,3]','now')")
    expect(await applyAutomaticImageTags(db, 1)).toBe(0)
  })
  it('stays disabled without explicit opt-in, categories or Pro access', async () => {
    config({enabled: false, metaIds: [5]})
    expect(await applyAutomaticImageTags(db, 1)).toBe(0)
    config({enabled: true, metaIds: []})
    expect(await applyAutomaticImageTags(db, 1)).toBe(0)
    config()
    vi.mocked(canUseProFeature).mockReturnValue(false)
    expect(await applyAutomaticImageTags(db, 1)).toBe(0)
    expect(findSimilarByClip).not.toHaveBeenCalled()
  })
  it('rechecks settings, seed identity and entitlement after the async search', async () => {
    vi.mocked(findSimilarByClip).mockImplementationOnce(async () => { config({enabled: false, metaIds: [5]}); return {seedId: 1, hasEmbedding: true, seedTileCount: 1, ids: [], hits: [2, 3, 4].map(id => ({id, score: 0.95, tileIndex: null}))} })
    expect(await applyAutomaticImageTags(db, 1)).toBe(0)
    config()
    hits()
    expect(await applyAutomaticImageTags(db, 1, () => { db.sqlite.exec("UPDATE media SET path='/changed.jpg' WHERE id=1") })).toBe(0)
    expect(assigned()).toEqual([{tagId: 11}])
  })
  it('propagates a library switch before writing', async () => {
    await expect(applyAutomaticImageTags(db, 1, () => { throw new Error('library_changed') })).rejects.toThrow('library_changed')
    expect(assigned()).toEqual([{tagId: 11}])
  })
  it('safely parses malformed or untrusted settings', () => {
    expect(parseAutomaticImageTags('invalid')).toEqual({enabled: false, metaIds: []})
    expect(parseAutomaticImageTags('{"enabled":"true","metaIds":[5,5,"6",0,-1,null]}')).toEqual({enabled: false, metaIds: [5]})
    expect(parseAutomaticImageTags('null')).toEqual({enabled: false, metaIds: []})
  })
})
