import {beforeEach, describe, expect, it, vi} from 'vitest'
import SceneScraperFields from '../assets/SceneScraperFields'
import type {Meta} from '@/types/stores'

const getMeta = vi.fn()
const getAssignedMetaForMediaType = vi.fn()
const pinMetaToMediaType = vi.fn()
const updateMetaInMediaTypeAssignment = vi.fn()
const createMeta = vi.fn()

vi.mock('@/services/typedApi', () => ({
  typedApi: {
    getMeta: (...args: unknown[]) => getMeta(...args),
    getAssignedMetaForMediaType: (...args: unknown[]) => getAssignedMetaForMediaType(...args),
    pinMetaToMediaType: (...args: unknown[]) => pinMetaToMediaType(...args),
    updateMetaInMediaTypeAssignment: (...args: unknown[]) => updateMetaInMediaTypeAssignment(...args),
    createMeta: (...args: unknown[]) => createMeta(...args),
  },
}))

import {
  bindExistingSceneScraperMeta,
  findMetaForSceneField,
  getSceneScraperFieldTemplates,
} from './ensureSceneScraperMeta'

describe('ensureSceneScraperMeta helpers', () => {
  const t = (key: string, fallback?: string) => {
    const map: Record<string, string> = {
      'scene_scraper.fields.release_date': 'Дата релиза',
      'scene_scraper.fields.studio': 'Студия',
      'scene_scraper.fields.performers': 'Исполнители',
      'scene_scraper.fields.tags': 'Теги',
    }
    return map[key] || fallback || key
  }

  beforeEach(() => {
    getMeta.mockReset()
    getAssignedMetaForMediaType.mockReset()
    pinMetaToMediaType.mockReset()
    updateMetaInMediaTypeAssignment.mockReset()
    createMeta.mockReset()
  })

  it('exposes all scene scraper field templates', () => {
    const fields = getSceneScraperFieldTemplates()
    expect(fields.length).toBe((SceneScraperFields as unknown[]).length)
    expect(fields.map((field) => field.key)).toEqual(
      (SceneScraperFields as Array<{key: string}>).map((field) => field.key),
    )
    expect(fields.every((field) => field.type && field.name)).toBe(true)
  })

  it('reuses common pinned library names via aliases', () => {
    const metas = [
      {id: 1, name: 'Tags', type: 'array'} as Meta,
      {id: 2, name: 'Girls', type: 'array', scraper: true} as Meta,
      {id: 3, name: 'Websites', type: 'array'} as Meta,
      {id: 4, name: 'Release', type: 'date'} as Meta,
      {id: 5, name: 'Cum', type: 'array'} as Meta,
    ]

    expect(findMetaForSceneField(metas, {key: 'tags', name: 'Tags', type: 'array'}, t, {
      preferMetaIds: [1, 2, 3, 4],
    })?.id).toBe(1)

    expect(findMetaForSceneField(metas, {key: 'performers', name: 'Performers', type: 'array'}, t, {
      preferMetaIds: [1, 2, 3, 4],
    })?.id).toBe(2)

    expect(findMetaForSceneField(metas, {key: 'studio', name: 'Studio', type: 'array'}, t, {
      preferMetaIds: [1, 2, 3, 4],
    })?.id).toBe(3)

    expect(findMetaForSceneField(metas, {key: 'release_date', name: 'Release date', type: 'date'}, t, {
      preferMetaIds: [1, 2, 3, 4],
    })?.id).toBe(4)
  })

  it('does not reuse a meta already claimed by another scraper slot', () => {
    const metas = [
      {id: 1, name: 'Tags', type: 'array'} as Meta,
      {id: 2, name: 'Girls', type: 'array'} as Meta,
    ]

    expect(findMetaForSceneField(metas, {key: 'tags', name: 'Tags', type: 'array'}, t, {
      preferMetaIds: [1, 2],
      excludeMetaIds: [1],
    })).toBeUndefined()

    expect(findMetaForSceneField(metas, {key: 'performers', name: 'Performers', type: 'array'}, t, {
      preferMetaIds: [1, 2],
      excludeMetaIds: [1],
    })?.id).toBe(2)
  })

  it('binds existing fields without creating new ones', async () => {
    getMeta.mockResolvedValue({
      data: [
        {id: 1, name: 'Tags', type: 'array'},
        {id: 2, name: 'Girls', type: 'array'},
        {id: 3, name: 'Websites', type: 'array'},
        {id: 4, name: 'Release', type: 'date'},
      ],
    })
    getAssignedMetaForMediaType.mockResolvedValue({
      data: [
        {metaId: 1, mediaTypeId: 10, scraper: null},
        {metaId: 2, mediaTypeId: 10, scraper: null},
        {metaId: 3, mediaTypeId: 10, scraper: null},
        {metaId: 4, mediaTypeId: 10, scraper: null},
      ],
    })
    updateMetaInMediaTypeAssignment.mockResolvedValue({data: {}})

    const result = await bindExistingSceneScraperMeta({mediaTypeId: 10, t})

    expect(result).toEqual({bound: true, pinnedFields: 0, mappedFields: 4})
    expect(createMeta).not.toHaveBeenCalled()
    expect(pinMetaToMediaType).not.toHaveBeenCalled()
    expect(updateMetaInMediaTypeAssignment).toHaveBeenCalledTimes(4)
  })

  it('refuses a partial silent bind even when some pinned fields match', async () => {
    getMeta.mockResolvedValue({
      data: [
        {id: 1, name: 'Tags', type: 'array'},
        {id: 2, name: 'Girls', type: 'array'},
      ],
    })
    getAssignedMetaForMediaType.mockResolvedValue({
      data: [
        {metaId: 1, mediaTypeId: 10, scraper: null},
        {metaId: 2, mediaTypeId: 10, scraper: null},
      ],
    })

    const result = await bindExistingSceneScraperMeta({mediaTypeId: 10, t})

    expect(result.bound).toBe(false)
    if (!result.bound) {
      expect(result.missingKeys).toEqual(['release_date', 'studio'])
    }
    expect(createMeta).not.toHaveBeenCalled()
    expect(pinMetaToMediaType).not.toHaveBeenCalled()
    expect(updateMetaInMediaTypeAssignment).not.toHaveBeenCalled()
  })

  it('ignores matching unpinned library fields during silent bind', async () => {
    getMeta.mockResolvedValue({
      data: [
        {id: 1, name: 'Tags', type: 'array'},
        {id: 2, name: 'Girls', type: 'array'},
        {id: 3, name: 'Websites', type: 'array'},
        {id: 4, name: 'Release', type: 'date'},
      ],
    })
    getAssignedMetaForMediaType.mockResolvedValue({data: []})

    const result = await bindExistingSceneScraperMeta({mediaTypeId: 10, t})

    expect(result.bound).toBe(false)
    expect(pinMetaToMediaType).not.toHaveBeenCalled()
    expect(updateMetaInMediaTypeAssignment).not.toHaveBeenCalled()
  })

  it('refuses to bind when no scraper fields are pinned', async () => {
    getMeta.mockResolvedValue({data: [{id: 5, name: 'Cum', type: 'array'}]})
    getAssignedMetaForMediaType.mockResolvedValue({data: []})

    const result = await bindExistingSceneScraperMeta({mediaTypeId: 10, t})

    expect(result.bound).toBe(false)
    if (!result.bound) {
      expect(result.missingKeys).toEqual([
        'release_date',
        'studio',
        'performers',
        'tags',
      ])
    }
    expect(createMeta).not.toHaveBeenCalled()
    expect(pinMetaToMediaType).not.toHaveBeenCalled()
    expect(updateMetaInMediaTypeAssignment).not.toHaveBeenCalled()
  })
})
