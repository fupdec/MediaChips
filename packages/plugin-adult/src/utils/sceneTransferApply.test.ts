import { describe, expect, it } from 'vitest'
import {
  applyTransferAllToFields,
  applyTransferToEmptyFields,
  hasSceneTransferSelection,
  shouldTransferEverything,
} from './sceneTransferApply'
import type { ScraperTransferField } from '../types/scraper'

describe('sceneTransferApply', () => {
  it('transfers all non-contained fields', () => {
    const fields: ScraperTransferField[] = [
      {
        dataType: 'bookmark',
        valueCurrent: '',
        valueReserved: '',
        valueScraper: 'Details text',
        key: 'details',
        meta: { id: 0, icon: 'bookmark', name: 'bookmark' },
        isTransfered: false,
        isAlreadyContain: false,
      },
      {
        dataType: 'string',
        valueCurrent: 'old',
        valueReserved: 'old',
        valueScraper: 'old',
        key: 'release_date',
        meta: { id: 1, icon: 'calendar', name: 'date', type: 'date' },
        isTransfered: false,
        isAlreadyContain: true,
      },
    ]

    const result = applyTransferAllToFields(fields)

    expect(result[0].isTransfered).toBe(true)
    expect(result[0].valueCurrent).toBe('Details text')
    expect(result[1].isTransfered).toBe(false)
  })
})

describe('applyTransferToEmptyFields', () => {
  const field = (over: Partial<ScraperTransferField>): ScraperTransferField => ({
    dataType: 'string',
    valueCurrent: null,
    valueReserved: null,
    valueScraper: 'scraped',
    key: 'k',
    meta: {id: 1, name: 'k'} as ScraperTransferField['meta'],
    isTransfered: false,
    isAlreadyContain: false,
    ...over,
  })

  it('fills empty scalar fields and keeps filled ones', () => {
    const [empty, blank, filled] = applyTransferToEmptyFields([
      field({valueCurrent: null}),
      field({valueCurrent: '  '}),
      field({valueCurrent: 'mine'}),
    ])
    expect([empty.isTransfered, empty.valueCurrent]).toEqual([true, 'scraped'])
    expect(blank.isTransfered).toBe(true)
    expect([filled.isTransfered, filled.valueCurrent]).toEqual([false, 'mine'])
  })

  it('treats a name that still equals the file name as empty', () => {
    const fields = applyTransferToEmptyFields([
      field({dataType: 'mediaName', valueCurrent: 'Studio.23.05.14.title', valueScraper: 'Real Title'}),
    ], {placeholderNames: ['studio.23.05.14.title.mp4', 'Studio.23.05.14.title']})
    expect(fields[0].valueCurrent).toBe('Real Title')
  })

  it('keeps a title the user typed', () => {
    const fields = applyTransferToEmptyFields([
      field({dataType: 'mediaName', valueCurrent: 'My own title', valueScraper: 'Real Title'}),
    ], {placeholderNames: ['file']})
    expect(fields[0]).toMatchObject({valueCurrent: 'My own title', isTransfered: false})
  })

  it('still adds new tags to list fields that already have values', () => {
    const [f] = applyTransferToEmptyFields([
      field({
        dataType: 'array',
        valueCurrent: ['Mine'],
        valueReserved: ['Mine'],
        valueScraper: ['Scraped'],
        scrapedTags: [{name: 'Scraped', selected: false, alreadyAssigned: false} as never],
      }),
    ])
    expect(f.valueCurrent).toEqual(['Mine', 'Scraped'])
  })

  it('skips fields that already contain the scraped value', () => {
    const [f] = applyTransferToEmptyFields([field({isAlreadyContain: true})])
    expect(f.isTransfered).toBe(false)
  })
})

describe('shouldTransferEverything', () => {
  const field = (isTransfered: boolean) => ({isTransfered}) as ScraperTransferField
  const marker = {selected: true, alreadyExists: false, unresolved: false}

  it('takes everything only when the form was not touched', () => {
    const empty = {fields: [field(false)], selectedPosterUrl: null, markers: []}
    expect(shouldTransferEverything({...empty, selectionTouched: false})).toBe(true)
    // A tag was picked and then cleared: Apply must not import everything.
    expect(shouldTransferEverything({...empty, selectionTouched: true})).toBe(false)
  })

  it('keeps an explicit selection as is', () => {
    expect(shouldTransferEverything({
      fields: [field(true), field(false)], selectionTouched: true,
    })).toBe(false)
    expect(hasSceneTransferSelection({fields: [], selectedPosterUrl: 'https://x/p.jpg'})).toBe(true)
    expect(hasSceneTransferSelection({fields: [], markers: [marker]})).toBe(true)
    expect(hasSceneTransferSelection({fields: [], markers: [{...marker, alreadyExists: true}]})).toBe(false)
  })
})
