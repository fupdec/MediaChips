import {describe, expect, it} from 'vitest'
import {capturePreset, fitPreset, parsePresets} from './bulkEditPresets'

const fields = [{key: 'rating', kind: 'preset', type: 'preset-rating'}, {key: 5, kind: 'meta', type: 'array'}]
const draft = {
  edits: {rating: 5, 5: 0}, values: {rating: 0.5, 5: [1]},
  tagSources: [{kind: 'tags_from' as const, source: 'name' as const, metaId: 5}],
}

describe('bulk edit presets', () => {
  it('stores only changed fields and survives a round trip', () => {
    const preset = {name: 'Up', ...capturePreset(fields, draft, null)}
    expect(preset.fields).toEqual([{key: 'rating', type: 'preset-rating', editType: 5, value: 0.5}])
    expect(parsePresets(JSON.stringify([preset]))).toEqual([preset])
    expect(fitPreset(preset, fields).partial).toBe(false)
  })

  it('stores a file action without field edits', () => {
    const file = {kind: 'move' as const, folder: '/a', subfolders: '{year}'}
    expect(capturePreset(fields, draft, file)).toEqual({fields: [], tagSources: [], file})
  })

  it('leaves out fields that are missing or have another type now', () => {
    const preset = {name: 'x', ...capturePreset(fields, {...draft, edits: {rating: 5, 5: 3}}, null)}
    const fitted = fitPreset(preset, [fields[0], {key: 5, kind: 'meta', type: 'string'}])
    expect(fitted.content.fields.map((entry) => entry.key)).toEqual(['rating'])
    expect(fitted.content.tagSources).toEqual([])
    expect(fitted.partial).toBe(true)
  })

  it('ignores broken data', () => {
    expect(parsePresets('{oops')).toEqual([])
    expect(parsePresets('[{"name":"x"}, null]')).toEqual([])
  })
})
