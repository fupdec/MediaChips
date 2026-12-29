import {describe, expect, it} from 'vitest'
import {
  applyCardMarqueeSelection,
  canStartCardMarquee,
  cardMarqueeAutoScrollDelta,
  cardMarqueeHits,
  cardMarqueeMovedEnough,
  nextCardMarqueeTouchOrder,
  cardMarqueeRectsIntersect,
  collectFolderMarqueeTiles,
  collectMainMediaGridCards,
  fillMissingVirtualGridMarqueeRects,
  normalizeCardMarqueeRect,
} from './cardMarquee'

describe('card marquee geometry', () => {
  it('normalizes a rectangle dragged in any direction', () => {
    expect(normalizeCardMarqueeRect(40, 10, 10, 50)).toEqual({
      left: 10,
      top: 10,
      right: 40,
      bottom: 50,
    })
  })

  it('treats touching edges as a miss and overlapping boxes as a hit', () => {
    const marquee = {left: 0, top: 0, right: 10, bottom: 10}
    expect(cardMarqueeRectsIntersect(marquee, {left: 10, top: 0, right: 20, bottom: 10})).toBe(false)
    expect(cardMarqueeRectsIntersect(marquee, {left: 9, top: 9, right: 12, bottom: 12})).toBe(true)
  })

  it('starts only after the pointer travels far enough', () => {
    expect(cardMarqueeMovedEnough({x: 0, y: 0}, {x: 3, y: 3})).toBe(false)
    expect(cardMarqueeMovedEnough({x: 0, y: 0}, {x: 5, y: 0})).toBe(true)
  })

  it('returns intersecting cards in page order', () => {
    const hits = cardMarqueeHits(
      {left: 0, top: 0, right: 50, bottom: 50},
      [
        {id: 3, rect: {left: 60, top: 0, right: 80, bottom: 20}},
        {id: 1, rect: {left: 0, top: 0, right: 20, bottom: 20}},
        {id: 2, rect: {left: 25, top: 25, right: 45, bottom: 45}},
      ],
      [1, 2, 3],
    )
    expect(hits).toEqual([1, 2])
  })

  it('remembers the card nearest the pointer as the last one the rectangle reached', () => {
    const rects = new Map([
      [1, {left: 0, top: 0, right: 20, bottom: 20}],
      [2, {left: 25, top: 0, right: 45, bottom: 20}],
    ])
    const first = nextCardMarqueeTouchOrder([], [1, 2], {x: 40, y: 10}, id => rects.get(id))
    expect(first).toEqual([1, 2])
    const reversed = nextCardMarqueeTouchOrder([2], [1, 2], {x: 5, y: 10}, id => rects.get(id))
    expect(reversed).toEqual([2, 1])
    expect(nextCardMarqueeTouchOrder(reversed, [2], {x: 30, y: 10}, id => rects.get(id))).toEqual([2])
  })

  it('replaces the current page unless the gesture toggles hits', () => {
    const page = [{id: 1}, {id: 2}, {id: 3}]
    expect(applyCardMarqueeSelection({
      baseline: [9, 1],
      page,
      hits: [2, 3],
      toggle: false,
    })).toEqual([9, 2, 3])
    expect(applyCardMarqueeSelection({
      baseline: [9, 1],
      page,
      hits: [1, 2],
      toggle: true,
    })).toEqual([9, 2])
    expect(applyCardMarqueeSelection({
      baseline: [9, 1, 2, 3],
      page,
      hits: [2],
      toggle: false,
      replaceAll: true,
    })).toEqual([2])
  })

  it('scrolls faster as the pointer sits closer to the edge', () => {
    expect(cardMarqueeAutoScrollDelta(200, 100, 500)).toBe(0)
    expect(cardMarqueeAutoScrollDelta(100, 100, 500)).toBe(-28)
    expect(cardMarqueeAutoScrollDelta(500, 100, 500)).toBe(28)
    expect(cardMarqueeAutoScrollDelta(124, 100, 500)).toBeLessThan(0)
  })
})

describe('card marquee targets', () => {
  it('starts from empty space in the main window and skips cards and controls', () => {
    const surface = document.createElement('div')
    surface.className = 'main-scroll'
    surface.innerHTML = `
      <div class="items-layout-container">
        <div id="items-control-deck"><button type="button">Sort</button></div>
        <div class="items-page-grid card-grid">
          <div class="retained-item">
            <div class="item" data-item-id="1">
              <span class="title">One</span>
              <span class="nested-tag-chip-wrap" draggable="true">Tag</span>
            </div>
          </div>
          <div class="gap"></div>
        </div>
      </div>
    `
    document.body.append(surface)
    const grid = surface.querySelector('.items-page-grid')!
    const gap = surface.querySelector('.gap')!
    const card = surface.querySelector('.item')!
    const chip = surface.querySelector('.nested-tag-chip-wrap')!
    const retained = surface.querySelector('.retained-item')!
    const button = surface.querySelector('button')!

    expect(canStartCardMarquee(gap, surface)).toBe(true)
    expect(canStartCardMarquee(grid, surface)).toBe(true)
    expect(canStartCardMarquee(surface, surface)).toBe(true)
    expect(canStartCardMarquee(card, surface)).toBe(false)
    expect(canStartCardMarquee(card.querySelector('.title'), surface)).toBe(false)
    expect(canStartCardMarquee(chip, surface)).toBe(false)
    expect(canStartCardMarquee(retained, surface)).toBe(false)
    expect(canStartCardMarquee(button, surface)).toBe(false)
    surface.remove()
  })

  it('does not start from a clickable chip outside the cards', () => {
    const surface = document.createElement('div')
    surface.innerHTML = '<div class="deck"><span class="v-chip"><i class="icon"></i></span></div>'
    expect(canStartCardMarquee(surface.querySelector('.icon'), surface)).toBe(false)
    expect(canStartCardMarquee(surface.querySelector('.deck'), surface)).toBe(true)
  })

  it('collects each media card once, including retained placeholders', () => {
    const root = document.createElement('div')
    root.innerHTML = `
      <div class="items-page-grid">
        <div class="retained-item item" data-item-id="4"></div>
        <div class="retained-item">
          <div class="item" data-item-id="5"></div>
        </div>
        <div class="item" data-item-id="5"></div>
      </div>
    `
    expect(collectMainMediaGridCards(root).map(el => el.dataset.itemId)).toEqual(['4', '5'])
  })

  it('collects masonry, square and list cards from the media page grid', () => {
    const root = document.createElement('div')
    root.innerHTML = `
      <div class="items-page-grid items-masonry-grid masonry-grid">
        <div class="masonry-column">
          <div class="item" data-item-id="7"></div>
          <div class="item" data-item-id="8"></div>
        </div>
      </div>
      <div class="items-page-grid items-masonry-grid items-masonry-grid--squares">
        <div class="item" data-item-id="9"></div>
      </div>
      <div class="items-page-grid list-grid">
        <div class="item" data-item-id="10"></div>
      </div>
    `
    expect(collectMainMediaGridCards(root).map(el => el.dataset.itemId)).toEqual(['7', '8', '9', '10'])
  })

  it('starts a masonry marquee from a column gap and skips the card', () => {
    const surface = document.createElement('div')
    surface.className = 'main-scroll'
    surface.innerHTML = `
      <div class="items-page-grid items-masonry-grid">
        <div class="masonry-column">
          <div class="item" data-item-id="1"></div>
          <div class="gap"></div>
        </div>
      </div>
    `
    document.body.append(surface)
    expect(canStartCardMarquee(surface.querySelector('.gap'), surface)).toBe(true)
    expect(canStartCardMarquee(surface.querySelector('.masonry-column'), surface)).toBe(true)
    expect(canStartCardMarquee(surface.querySelector('.item'), surface)).toBe(false)
    surface.remove()
  })

  it('collects folder, pending and media tiles once', () => {
    const root = document.createElement('div')
    root.innerHTML = `
      <div class="items-page-grid">
        <button class="folder-browse-tile" data-folder-path="/a"></button>
        <div class="folders-virtual-grid__cell" data-item-id="3">
          <button data-item-id="3"></button>
        </div>
        <button class="folder-pending-tile" data-pending-path="/new.mp4"></button>
      </div>
    `
    expect(collectFolderMarqueeTiles(root).map(tile => tile.key)).toEqual([
      'folder:/a',
      'media:3',
      'file:/new.mp4',
    ])
  })

  it('fills virtual slots that are not mounted, including a shifted window', () => {
    const scroller = document.createElement('div')
    scroller.getBoundingClientRect = () => ({
      x: 0, y: 0, left: 0, top: 0, right: 400, bottom: 400, width: 400, height: 400, toJSON: () => ({}),
    }) as DOMRect
    const root = document.createElement('div')
    root.innerHTML = `
      <div class="items-page-grid items-virtual-grid"
        data-column-count="2"
        data-row-height="100"
        data-window-start="1"
        style="--card-width: 80px; column-gap: 10px; row-gap: 10px;"></div>
    `
    const grid = root.querySelector<HTMLElement>('.items-virtual-grid')!
    grid.getBoundingClientRect = () => ({
      x: 20, y: 40, left: 20, top: 40, right: 220, bottom: 340, width: 200, height: 300, toJSON: () => ({}),
    }) as DOMRect
    scroller.append(root)

    const cache = new Map<number, {left: number, top: number, right: number, bottom: number}>()
    cache.set(11, {left: 110, top: 40, right: 190, bottom: 130})
    fillMissingVirtualGridMarqueeRects(root, scroller, [11, 12, 13, 14], cache)

    expect(cache.get(11)).toEqual({left: 110, top: 40, right: 190, bottom: 130})
    // windowStart 1: id 12 is absolute index 2 → row 1, column 0
    expect(cache.get(12)).toEqual({left: 20, top: 140, right: 100, bottom: 230})
    expect(cache.get(13)).toEqual({left: 110, top: 140, right: 190, bottom: 230})
    expect(cache.get(14)).toEqual({left: 20, top: 240, right: 100, bottom: 330})
  })

  it('reads virtual grid gaps from the layout CSS variables', () => {
    const scroller = document.createElement('div')
    scroller.getBoundingClientRect = () => ({
      x: 0, y: 0, left: 0, top: 0, right: 400, bottom: 400, width: 400, height: 400, toJSON: () => ({}),
    }) as DOMRect
    const root = document.createElement('div')
    root.innerHTML = `
      <div class="items-page-grid items-virtual-grid"
        data-column-count="2"
        data-row-height="100"
        data-window-start="0"
        style="--card-width: 80px; --grid-gap-x: 10px; --grid-gap-y: 10px;"></div>
    `
    const grid = root.querySelector<HTMLElement>('.items-virtual-grid')!
    grid.getBoundingClientRect = () => ({
      x: 20, y: 40, left: 20, top: 40, right: 220, bottom: 340, width: 200, height: 300, toJSON: () => ({}),
    }) as DOMRect
    scroller.append(root)

    const cache = new Map<number, {left: number, top: number, right: number, bottom: number}>()
    fillMissingVirtualGridMarqueeRects(root, scroller, [1, 2], cache)
    expect(cache.get(2)).toEqual({left: 110, top: 40, right: 190, bottom: 130})
  })

  it('does not invent slots for unmounted tag chips', () => {
    const scroller = document.createElement('div')
    const root = document.createElement('div')
    root.innerHTML = `
      <div class="items-page-grid items-virtual-grid"
        data-column-count="4"
        data-row-height="40"
        data-window-start="0">
        <div class="virtual-grid-row chips-grid"></div>
      </div>
    `
    const cache = new Map<number, {left: number, top: number, right: number, bottom: number}>()
    fillMissingVirtualGridMarqueeRects(root, scroller, [1, 2], cache)
    expect(cache.size).toBe(0)
  })

  it('does not start a folder marquee from a folder tile', () => {
    const surface = document.createElement('div')
    surface.className = 'main-scroll'
    surface.innerHTML = `
      <div class="items-page-grid">
        <div class="gap"></div>
        <button class="folder-browse-tile" data-folder-path="/a"></button>
      </div>
    `
    document.body.append(surface)
    expect(canStartCardMarquee(surface.querySelector('.gap'), surface)).toBe(true)
    expect(canStartCardMarquee(surface.querySelector('.folder-browse-tile'), surface)).toBe(false)
    surface.remove()
  })
})
