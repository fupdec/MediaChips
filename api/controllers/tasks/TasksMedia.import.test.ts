import {rmSync, writeFileSync} from 'node:fs'
import {expect, it, vi} from 'vitest'
import {closeTestDb, createTestDb} from '../../db/testUtils/createTestDb'
import {createMediaTypesRepository} from '../../db/repositories/mediaTypes'
import {clearHomeNavCountsCache, getHomeNavCounts} from '../../services/homeNavCounts'
import {clearMediaListTotalsCache, getCachedUnfilteredTotal, setCachedUnfilteredTotal} from '../../services/mediaListTotalsCache'
import type {ApiDb} from '../../types/db'
import createTaskControllerShared from './taskControllerShared'
import type {ApiRequest, ApiResponse} from '../../types/http'
import createTasksMediaController from './TasksMedia.controller'

it('refreshes list and sidebar totals after importing the first custom file', async () => {
  const fixture = createTestDb('custom-import')
  const path = fixture.dbPath + '.txt'
  const shared = createTaskControllerShared({...fixture, path: fixture.dbPath} as ApiDb)
  try {
    writeFileSync(path, 'custom file')
    const type = createMediaTypesRepository(fixture.drizzle).create({name: 'Documents', type: 'file', extensions: 'txt'})
    clearHomeNavCountsCache()
    expect(getHomeNavCounts(shared.db).byType).toEqual([])
    setCachedUnfilteredTotal(type.id, 0)
    const res = {status: vi.fn().mockReturnThis(), send: vi.fn()}
    await createTasksMediaController(shared).addMedia({body: {type, path}} as ApiRequest, res as unknown as ApiResponse)
    expect(res.status).toHaveBeenCalledWith(201)
    expect(getCachedUnfilteredTotal(type.id)).toBeNull()
    expect(getHomeNavCounts(shared.db).byType).toEqual([{mediaTypeId: type.id, count: 1}])
  } finally {
    clearHomeNavCountsCache()
    clearMediaListTotalsCache()
    closeTestDb(fixture)
    rmSync(path, {force: true})
  }
})
