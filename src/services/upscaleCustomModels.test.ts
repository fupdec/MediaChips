import {describe, expect, it} from 'vitest'
import {formatModelSizeMb, orderCustomUpscaleUploads} from './upscaleCustomModels'

describe('orderCustomUpscaleUploads', () => {
  it('uploads weights before graphs and archives last', () => {
    const files = [{name: 'a.param'}, {name: 'pack.zip'}, {name: 'a.BIN'}]
    expect(orderCustomUpscaleUploads(files).map((file) => file.name)).toEqual(['a.BIN', 'a.param', 'pack.zip'])
  })
})

describe('formatModelSizeMb', () => {
  it('rounds large models and keeps one decimal for small ones', () => {
    expect(formatModelSizeMb(33_424_520)).toBe('32')
    expect(formatModelSizeMb(2_435_272)).toBe('2.3')
  })
})
