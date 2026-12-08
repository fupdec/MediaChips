import {describe, expect, it} from 'vitest'
import {
  canNestCategoryUnder,
  canReparentCategory,
  categoryDropState,
  categoryPathLabel,
  flattenTagCategories,
  hasEmptyCategoryNestTarget,
  isTagCategoryGroup,
  isTagCategoryLeaf,
  leafCategoryOptions,
} from './tagCategoryTree'

describe('tagCategoryTree', () => {
  it('rejects nesting a category under itself or a descendant', () => {
    const metas = [
      {id: 1, name: 'People', type: 'array' as const, parentMetaId: null, hidden: false, order: 0, icon: 'account'},
      {id: 2, name: 'Hair', type: 'array' as const, parentMetaId: 1, hidden: false, order: 0, icon: 'hair-dryer'},
    ]
    expect(canReparentCategory(1, 2, metas, 0)).toBe(false)
    expect(canReparentCategory(1, 1, metas, 0)).toBe(false)
    expect(canReparentCategory(2, null, metas, 0)).toBe(true)
  })

  it('treats categories with children as groups', () => {
    const metas = [
      {id: 1, name: 'People', type: 'array' as const, parentMetaId: null, hidden: false, order: 0, icon: 'account'},
      {id: 2, name: 'Hair', type: 'array' as const, parentMetaId: 1, hidden: false, order: 0, icon: 'hair-dryer'},
    ]
    expect(isTagCategoryGroup(metas[0], metas)).toBe(true)
    expect(isTagCategoryLeaf(metas[0], metas)).toBe(false)
    expect(isTagCategoryLeaf(metas[1], metas)).toBe(true)
    expect(leafCategoryOptions(metas).map((item) => item.id)).toEqual([2])
    expect(canNestCategoryUnder(metas[0], metas, 4)).toBe(true)
    expect(canNestCategoryUnder(metas[1], metas, 4)).toBe(false)
    expect(canNestCategoryUnder(metas[1], metas, 0)).toBe(true)
    expect(flattenTagCategories(metas).map((row) => [row.meta.id, row.depth, row.isGroup])).toEqual([
      [1, 0, true],
      [2, 1, false],
    ])
  })

  it('hides category nest-drag when every leaf has tags and nothing is a group', () => {
    const leaves = [
      {id: 1, name: 'Girls', type: 'array' as const, parentMetaId: null, hidden: false, order: 0, icon: 'account'},
      {id: 2, name: 'Tags', type: 'array' as const, parentMetaId: null, hidden: false, order: 1, icon: 'tag'},
    ]
    expect(hasEmptyCategoryNestTarget(leaves, {1: 10, 2: 4})).toBe(false)
    expect(hasEmptyCategoryNestTarget(leaves, {1: 10, 2: 0})).toBe(true)
    expect(hasEmptyCategoryNestTarget(
      [
        {id: 1, name: 'People', type: 'array' as const, parentMetaId: null, hidden: false, order: 0, icon: 'account'},
        {id: 2, name: 'Hair', type: 'array' as const, parentMetaId: 1, hidden: false, order: 0, icon: 'hair-dryer'},
      ],
      {1: 0, 2: 8},
    )).toBe(true)
  })

  it('builds nested picker labels from names and never falls back to ids', () => {
    const nested = [
      {id: 1, name: 'People', type: 'array' as const, parentMetaId: null, hidden: false, order: 0, icon: 'account'},
      {id: 2, name: 'Hair', type: 'array' as const, parentMetaId: 1, hidden: false, order: 0, icon: 'hair-dryer'},
    ]
    expect(categoryPathLabel(2, nested)).toBe('People › Hair')
    expect(leafCategoryOptions(nested)[0].pickerTitle).toBe('People › Hair')

    const danglingParent = [
      {id: 5, name: 'Tags', type: 'array' as const, parentMetaId: 28, hidden: false, order: 0, icon: 'tag'},
    ]
    expect(categoryPathLabel(5, danglingParent)).toBe('Tags')
    expect(leafCategoryOptions(danglingParent)[0].pickerTitle).toBe('Tags')

    const unnamedParent = [
      {id: 28, name: '  ', type: 'array' as const, parentMetaId: null, hidden: false, order: 0, icon: 'folder'},
      {id: 5, name: 'Tags', type: 'array' as const, parentMetaId: 28, hidden: false, order: 0, icon: 'tag'},
    ]
    expect(categoryPathLabel(5, unnamedParent)).toBe('Tags')
  })

  it('reuses catalog indexes across picker labels and refreshes them on the next call', () => {
    let idReads = 0
    const metas = Array.from({length: 100}, (_, index) => ({
      get id() { idReads++; return index + 1 },
      name: `Category ${index}`,
      type: 'array' as const,
      parentMetaId: null as number | null,
      hidden: false,
      order: index,
      icon: 'tag',
    }))
    const options = leafCategoryOptions(metas)
    expect(options).toHaveLength(100)
    expect(options.map(item => item.pickerTitle)).toEqual(metas.map(item => item.name))
    // Includes forest construction, output copies and label lookups; no per-leaf catalog scans.
    expect(idReads).toBeLessThanOrEqual(100 * 6)
    metas[0].name = 'Renamed'
    metas[1].parentMetaId = 1
    const refreshed = leafCategoryOptions(metas)
    expect(refreshed.some(item => item.id === 1)).toBe(false)
    expect(refreshed.find(item => item.id === 2)?.pickerTitle).toBe('Renamed › Category 1')
    expect(options[0].pickerTitle).toBe('Category 0')
  })

  it('resolves sidebar drop states for dragged tags and categories', () => {
    const metas = [
      {id: 1, name: 'People', type: 'array' as const, parentMetaId: null, hidden: false, order: 0, icon: 'account'},
      {id: 2, name: 'Hair', type: 'array' as const, parentMetaId: 1, hidden: false, order: 0, icon: 'hair-dryer'},
      {id: 3, name: 'Places', type: 'array' as const, parentMetaId: null, hidden: false, order: 1, icon: 'map'},
    ]
    expect(categoryDropState(metas[2], metas, {}, 0)).toBeNull()
    expect(categoryDropState(metas[0], metas, {tagMetaIds: [3]}, 0)).toBe('blocked')
    expect(categoryDropState(metas[2], metas, {tagMetaIds: [3]}, 0)).toBe('source')
    expect(categoryDropState(metas[1], metas, {tagMetaIds: [3]}, 0)).toBe('ready')
    expect(categoryDropState(metas[0], metas, {metaId: 1}, 0)).toBe('source')
    expect(categoryDropState(metas[1], metas, {metaId: 1}, 0)).toBe('blocked')
  })
})
