import {describe, expect, it} from 'vitest'
import {comicReadPercent, comicSeriesLabel} from '@shared/comics'
import {buildSpreads, clickZone, comicCommand, fitSpread, pageAtOffset, spreadIndexOf} from './comicReader'

const never = () => false

describe('buildSpreads', () => {
  it('shows every page alone in the single and vertical layouts', () => {
    expect(buildSpreads(3, 'single', never)).toEqual([[0], [1], [2]])
    expect(buildSpreads(2, 'vertical', never)).toEqual([[0], [1]])
  })

  it('pairs pages after the cover and leaves an odd last page alone', () => {
    expect(buildSpreads(6, 'double', never)).toEqual([[0], [1, 2], [3, 4], [5]])
    expect(buildSpreads(0, 'double', never)).toEqual([])
  })

  it('never pairs a double-page scan', () => {
    const spreads = buildSpreads(7, 'double', (page) => page === 2)
    expect(spreads).toEqual([[0], [1], [2], [3, 4], [5, 6]])
    expect(spreads.flat()).toEqual([0, 1, 2, 3, 4, 5, 6])
    expect(spreadIndexOf(spreads, 4)).toBe(3)
  })
})

describe('fitSpread', () => {
  const page = {width: 1000, height: 1500}

  it('fits the whole spread into the window', () => {
    expect(fitSpread([page], {width: 1600, height: 900}, 'screen', 1)).toEqual([{width: 600, height: 900}])
    expect(fitSpread([page, page], {width: 800, height: 900}, 'screen', 1)).toEqual([
      {width: 400, height: 600}, {width: 400, height: 600},
    ])
  })

  it('gives pages of different sizes one height', () => {
    const [left, right] = fitSpread([page, {width: 500, height: 750}], {width: 5000, height: 900}, 'screen', 1)
    expect(left).toEqual(right)
  })

  it('fits the width, keeps the original size and zooms', () => {
    expect(fitSpread([page], {width: 500, height: 100}, 'width', 1)).toEqual([{width: 500, height: 750}])
    expect(fitSpread([page], {width: 500, height: 100}, 'original', 2)).toEqual([{width: 2000, height: 3000}])
    expect(fitSpread([{width: 0, height: 0}], {width: 1, height: 1}, 'screen', 1)).toEqual([])
  })
})

describe('reader controls', () => {
  const key = (event: Partial<KeyboardEvent>) => ({
    key: '', code: '', shiftKey: false, ctrlKey: false, metaKey: false, altKey: false, ...event,
  })

  it('follows the reading direction', () => {
    expect(comicCommand(key({key: 'ArrowRight'}), 'ltr')).toBe('next')
    expect(comicCommand(key({key: 'ArrowRight'}), 'rtl')).toBe('previous')
    expect(clickZone(0.9, 'ltr')).toBe('next')
    expect(clickZone(0.9, 'rtl')).toBe('previous')
    expect(clickZone(0.1, 'rtl')).toBe('next')
    expect(clickZone(0.5, 'rtl')).toBe('chrome')
  })

  it('reads letters by physical key and leaves system shortcuts alone', () => {
    expect(comicCommand(key({key: 'а', code: 'KeyF'}), 'ltr')).toBe('fullscreen')
    expect(comicCommand(key({key: 'f', code: 'KeyF', metaKey: true}), 'ltr')).toBeNull()
    expect(comicCommand(key({key: ' ', shiftKey: true}), 'rtl')).toBe('previous')
  })

  it('finds the page in the middle of the window', () => {
    expect(pageAtOffset([0, 100, 250], 0)).toBe(0)
    expect(pageAtOffset([0, 100, 250], 249)).toBe(1)
    expect(pageAtOffset([0, 100, 250], 9999)).toBe(2)
    expect(pageAtOffset([], 10)).toBe(0)
  })
})

describe('comic progress and series', () => {
  it('counts an untouched comic as unread', () => {
    expect(comicReadPercent({pageCount: 20, currentPage: 0, finished: 0})).toBe(0)
    expect(comicReadPercent({pageCount: 20, currentPage: 9, finished: 0})).toBe(50)
    expect(comicReadPercent({pageCount: 20, currentPage: 0, finished: 1})).toBe(100)
    expect(comicReadPercent({})).toBe(0)
  })

  it('builds the series line from what is known', () => {
    expect(comicSeriesLabel({series: 'Saga', volume: '2', number: '7'})).toBe('Saga (2) #7')
    expect(comicSeriesLabel({series: 'Saga'})).toBe('Saga')
    expect(comicSeriesLabel({number: '7'})).toBe('')
  })
})
