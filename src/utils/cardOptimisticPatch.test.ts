import {describe, expect, it} from 'vitest'
import {
  appendTagRef,
  applyBulkTagChanges,
  applyBulkValueChanges,
  buildBulkPresetPatch,
} from './cardOptimisticPatch'

describe('appendTagRef', () => {
  it('appends a missing tag and keeps existing ones', () => {
    expect(appendTagRef([{tagId: 1, metaId: 2}], 3, 2)).toEqual([
      {tagId: 1, metaId: 2},
      {tagId: 3, metaId: 2},
    ])
  })

  it('does not duplicate an existing tag id', () => {
    expect(appendTagRef([{tagId: 3, metaId: 2}], 3, 9)).toEqual([{tagId: 3, metaId: 2}])
  })
})

describe('buildBulkPresetPatch', () => {
  it('clears and replaces rating/favorite/views', () => {
    expect(buildBulkPresetPatch([
      {field: 'rating', editType: 1, value: 5},
      {field: 'favorite', editType: 2, value: 1},
      {field: 'views', editType: 2, value: '12'},
    ])).toEqual({rating: 0, favorite: true, views: 12})
  })

  it('ignores keep/add modes', () => {
    expect(buildBulkPresetPatch([
      {field: 'rating', editType: 0, value: 5},
      {field: 'rating', editType: 3, value: 5},
    ])).toEqual({})
  })
})

describe('applyBulkValueChanges', () => {
  it('replaces and clears scalar meta values', () => {
    expect(applyBulkValueChanges(
      [{metaId: 1, value: 'a'}, {metaId: 2, value: 'b'}],
      [
        {metaId: 1, editType: 2, metaType: 'string', value: 'z'},
        {metaId: 2, editType: 1, metaType: 'string', value: null},
        {metaId: 3, editType: 2, metaType: 'number', value: 7},
        {metaId: 9, editType: 3, metaType: 'array', value: [1]},
      ],
    )).toEqual([
      {metaId: 1, value: 'z'},
      {metaId: 3, value: 7},
    ])
  })
})

describe('applyBulkTagChanges', () => {
  it('clears, replaces and adds tags per meta', () => {
    const tags = [
      {tagId: 1, metaId: 10},
      {tagId: 2, metaId: 10},
      {tagId: 3, metaId: 20},
    ]
    expect(applyBulkTagChanges(tags, [
      {metaId: 10, editType: 1, metaType: 'array', value: []},
      {metaId: 20, editType: 2, metaType: 'array', value: [8, 9]},
      {metaId: 30, editType: 3, metaType: 'array', value: [4, 4]},
    ])).toEqual([
      {tagId: 8, metaId: 20},
      {tagId: 9, metaId: 20},
      {tagId: 4, metaId: 30},
    ])
  })

  it('removes selected tags without clearing the rest of the meta', () => {
    const tags = [
      {tagId: 1, metaId: 10},
      {tagId: 2, metaId: 10},
      {tagId: 3, metaId: 10},
      {tagId: 4, metaId: 20},
    ]
    expect(applyBulkTagChanges(tags, [
      {metaId: 10, editType: 4, metaType: 'array', value: [2, 99, 2]},
    ])).toEqual([
      {tagId: 1, metaId: 10},
      {tagId: 3, metaId: 10},
      {tagId: 4, metaId: 20},
    ])
  })
})
