import {describe, expect, it} from 'vitest'
import {buildBulkEditSteps, fileDraftToStep} from './bulkEditSteps'

const fields = [
  {key: 'rating', kind: 'preset', type: 'preset-rating'},
  {key: 'favorite', kind: 'preset', type: 'preset-favorite'},
  {key: 5, kind: 'meta', type: 'array'},
  {key: 6, kind: 'meta', type: 'string'},
  {key: 7, kind: 'meta', type: 'boolean'},
]

describe('buildBulkEditSteps', () => {
  it('keeps untouched fields out and puts tags from names last', () => {
    expect(buildBulkEditSteps(fields, {
      edits: {rating: 2, favorite: 2, 5: 4, 6: 0, 7: 2},
      values: {rating: 4, favorite: 0, 5: [1], 6: 'x', 7: 0},
      tagSources: [{kind: 'tags_from', source: 'name', metaId: 5}],
    })).toEqual([
      {kind: 'field', field: 'rating', editType: 2, value: 4},
      {kind: 'field', field: 'favorite', editType: 2, value: false},
      {kind: 'meta', metaId: 5, editType: 4, value: [1]},
      {kind: 'meta', metaId: 7, editType: 2, value: 0},
      {kind: 'tags_from', source: 'name', metaId: 5},
    ])
  })

  it('clears on an empty replace and skips adding no tags', () => {
    expect(buildBulkEditSteps(fields, {edits: {5: 3, 6: 2}, values: {5: [], 6: ''}, tagSources: []}))
      .toEqual([{kind: 'meta', metaId: 6, editType: 1}])
    expect(buildBulkEditSteps(fields, {edits: {5: 2}, values: {5: []}, tagSources: []}))
      .toEqual([{kind: 'meta', metaId: 5, editType: 1}])
  })
})

it('waits for the values a file step needs', () => {
  const rename = {kind: 'rename' as const, template: ' ', find: '', replace: ''}
  expect(fileDraftToStep({...rename, mode: 'template'})).toBeNull()
  expect(fileDraftToStep({...rename, mode: 'replace'})).toBeNull()
  expect(fileDraftToStep({...rename, mode: 'replace', find: 'a'})).toEqual({kind: 'rename', mode: 'replace', find: 'a', replace: ''})
  expect(fileDraftToStep({...rename, mode: 'clean'})).toEqual({kind: 'rename', mode: 'clean'})
  expect(fileDraftToStep({kind: 'move', folder: ' ', subfolders: ''})).toBeNull()
  expect(fileDraftToStep({kind: 'move', folder: '/a', subfolders: ''})).toEqual({kind: 'move', folder: '/a'})
})
