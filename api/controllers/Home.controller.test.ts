import { describe, it, expect, vi, beforeEach } from 'vitest'
import type { ApiRequest, ApiResponse } from '../types/http'

const {
  getHomeMedia,
  getRandomMarks,
  getHomeHealth,
  getHomeHealthLite,
  getHomeExtendedStats,
  getHomeNavCounts,
  getHomeSimilar,
  getCreatedCalendarMonth,
  searchMediaByName,
  searchTagsByName,
  searchGlobal,
} = vi.hoisted(() => ({
  getHomeMedia: vi.fn(),
  getRandomMarks: vi.fn(),
  getHomeHealth: vi.fn(),
  getHomeHealthLite: vi.fn(),
  getHomeExtendedStats: vi.fn(),
  getHomeNavCounts: vi.fn(),
  getHomeSimilar: vi.fn(),
  getCreatedCalendarMonth: vi.fn(),
  searchMediaByName: vi.fn(),
  searchTagsByName: vi.fn(),
  searchGlobal: vi.fn(),
}))

vi.mock('../services/homeMedia', () => ({
  getHomeMedia,
}))

vi.mock('../services/homeMarkers', () => ({
  getRandomMarks,
}))

vi.mock('../services/homeHealth', () => ({
  getHomeHealth,
  getHomeHealthLite,
}))

vi.mock('../services/homeExtendedStats', () => ({
  getHomeExtendedStats,
}))

vi.mock('../services/homeNavCounts', () => ({
  getHomeNavCounts,
}))

vi.mock('../services/homeSimilar', () => ({
  getHomeSimilar,
}))

vi.mock('../services/homeCreatedCalendar', () => ({
  getCreatedCalendarMonth,
}))

vi.mock('../services/globalSearch', () => ({
  searchMediaByName,
  searchTagsByName,
  searchGlobal,
}))

import createHomeController from './Home.controller'

function createResponse() {
  const res = {
    statusCode: 200,
    body: undefined as unknown,
    status(code: number) {
      res.statusCode = code
      return res
    },
    send(payload: unknown) {
      res.body = payload
      return res
    },
  }

  return res as ApiResponse & {statusCode: number; body: unknown}
}

describe('Home.controller', () => {
  const controller = createHomeController({} as never)

  beforeEach(() => {
    vi.clearAllMocks()
  })

  it('returns home media with parsed limits', async () => {
    const payload = {continue: [], favorites: [], topViews: [], inbox: []}
    getHomeMedia.mockResolvedValue(payload)

    const req = {
      query: {
        continueLimit: '5',
        favoritesLimit: '6',
        topViewsLimit: '7',
        inboxLimit: '9',
      },
    } as unknown as ApiRequest
    const res = createResponse()

    await controller.getMedia(req, res)

    expect(getHomeMedia).toHaveBeenCalledWith({}, {
      continue: 5,
      favorites: 6,
      topViews: 7,
      inbox: 9,
    })
    expect(res.statusCode).toBe(200)
    expect(res.body).toEqual(payload)
  })

  it('treats zero inboxLimit as skipped', async () => {
    getHomeMedia.mockResolvedValue({inbox: []})

    const req = {
      query: {
        continueLimit: '0',
        favoritesLimit: '0',
        topViewsLimit: '0',
        inboxLimit: '0',
      },
    } as unknown as ApiRequest
    const res = createResponse()

    await controller.getMedia(req, res)

    expect(getHomeMedia).toHaveBeenCalledWith({}, {
      continue: 0,
      favorites: 0,
      topViews: 0,
      inbox: 0,
    })
  })

  it('returns random markers with a capped limit', async () => {
    getRandomMarks.mockResolvedValue([{id: 1}])

    const req = {query: {limit: '99'}} as unknown as ApiRequest
    const res = createResponse()

    await controller.getMarkers(req, res)

    expect(getRandomMarks).toHaveBeenCalledWith({}, 16)
    expect(res.statusCode).toBe(200)
    expect(res.body).toEqual({marks: [{id: 1}]})
  })

  it('returns home similar media', async () => {
    const payload = {seed: {id: 7, name: 'Seed', reason: 'viewed'}, items: [{id: 8}]}
    getHomeSimilar.mockResolvedValue(payload)

    const req = {query: {limit: '6'}} as unknown as ApiRequest
    const res = createResponse()

    await controller.getSimilar(req, res)

    expect(getHomeSimilar).toHaveBeenCalledWith({}, {limit: 6})
    expect(res.statusCode).toBe(200)
    expect(res.body).toEqual(payload)
  })

  it('forwards excludeSeedId for similar reshuffle', async () => {
    const payload = {seed: {id: 9, name: 'Other', reason: 'any'}, items: [{id: 10}]}
    getHomeSimilar.mockResolvedValue(payload)

    const req = {query: {limit: '6', excludeSeedId: '7'}} as unknown as ApiRequest
    const res = createResponse()

    await controller.getSimilar(req, res)

    expect(getHomeSimilar).toHaveBeenCalledWith({}, {limit: 6, excludeSeedId: 7})
    expect(res.statusCode).toBe(200)
    expect(res.body).toEqual(payload)
  })

  it('returns created calendar for a month', async () => {
    const payload = {
      year: 2026,
      month: 8,
      days: [{day: '2026-08-12', count: 3}],
      totalInMonth: 3,
      totalWithDate: 10,
      totalMissingDate: 2,
    }
    getCreatedCalendarMonth.mockReturnValue(payload)

    const req = {query: {year: '2026', month: '8'}} as unknown as ApiRequest
    const res = createResponse()

    await controller.getCreatedCalendar(req, res)

    expect(getCreatedCalendarMonth).toHaveBeenCalledWith({}, 2026, 8)
    expect(res.statusCode).toBe(200)
    expect(res.body).toEqual(payload)
  })

  it('returns 500 when extended stats fail', async () => {
    getHomeExtendedStats.mockRejectedValue(new Error('db unavailable'))

    const req = {} as ApiRequest
    const res = createResponse()

    await controller.getExtendedStats(req, res)

    expect(res.statusCode).toBe(500)
    expect(res.body).toEqual({message: 'db unavailable'})
  })

  it('returns slim nav counts', () => {
    const payload = {
      byType: [{mediaTypeId: 1, count: 12}],
      markers: 4,
      playlists: 3,
    }
    getHomeNavCounts.mockReturnValue(payload)

    const req = {} as ApiRequest
    const res = createResponse()

    controller.getNavCounts(req, res)

    expect(getHomeNavCounts).toHaveBeenCalledWith({})
    expect(res.statusCode).toBe(200)
    expect(res.body).toEqual(payload)
  })

  it('searches globally using the request body query', async () => {
    searchGlobal.mockResolvedValue({media: [], tags: []})

    const req = {body: {q: 'matrix'}} as ApiRequest
    const res = createResponse()

    await controller.searchGlobal(req, res)

    expect(searchGlobal).toHaveBeenCalledWith({}, 'matrix', {
      limit: undefined,
      tagIds: undefined,
      deep: false,
      suggestSimilar: false,
    })
    expect(res.statusCode).toBe(200)
    expect(res.body).toEqual({media: [], tags: []})
  })
})
