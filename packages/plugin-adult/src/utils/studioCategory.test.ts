import {describe, expect, it} from 'vitest'
import {isStudioCategory} from './studioCategory'
import type {Meta} from '@/types/stores'

describe('isStudioCategory', () => {
  it('matches scraper=studio assignments and common names', () => {
    expect(isStudioCategory({id: 3, type: 'array', name: 'Other'} as Meta, [
      {metaId: 3, scraper: 'studio'},
    ])).toBe(true)
    expect(isStudioCategory({id: 4, type: 'array', name: 'Studios'} as Meta)).toBe(true)
    expect(isStudioCategory({id: 5, type: 'array', name: 'Сайты'} as Meta)).toBe(true)
    expect(isStudioCategory({id: 6, type: 'array', name: 'Girls'} as Meta)).toBe(false)
    expect(isStudioCategory({id: 7, type: 'string', name: 'Studio'} as Meta)).toBe(false)
  })
})
