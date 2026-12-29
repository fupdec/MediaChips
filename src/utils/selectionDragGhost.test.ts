import {afterEach, describe, expect, it, vi} from 'vitest'
import {
  SELECTION_DRAG_GHOST_LIMIT,
  buildSelectionDragGhost,
  loadedCardThumbSrc,
  selectionDragGhostStickers,
  setSelectionDragImage,
} from './selectionDragGhost'

describe('selectionDragGhost', () => {
  afterEach(() => {
    vi.useRealTimers()
    document.body.innerHTML = ''
  })

  it('returns null without stickers', () => {
    expect(buildSelectionDragGhost([], 0)).toBeNull()
  })

  it('draws a sticker pile and badges the full selection count', () => {
    const ghost = buildSelectionDragGhost([
      {id: 1, src: '/thumb/1.jpg', fill: '#111', aspect: 16 / 9},
      {id: 2, src: null, fill: '#222', aspect: 1},
      {id: 3, src: '/thumb/3.jpg', fill: '#333', aspect: 16 / 9},
    ], 12)!
    expect(ghost.querySelectorAll('.selection-drag-ghost__sticker')).toHaveLength(3)
    expect(ghost.querySelectorAll('img')).toHaveLength(2)
    expect(ghost.querySelector('.selection-drag-ghost__count')?.textContent).toBe('12')
  })

  it('caps the painted stickers and still reports the full count', () => {
    const ids = Array.from({length: 12}, (_, index) => index + 1)
    const stickers = selectionDragGhostStickers(ids, 12, ids)
    expect(stickers).toHaveLength(SELECTION_DRAG_GHOST_LIMIT)
    expect(stickers[stickers.length - 1]?.id).toBe(12)
  })

  it('reads a thumbnail already shown on the inspector sticker or the grid card', () => {
    document.body.innerHTML = `
      <div class="item" data-item-id="4"><img src="/grid/4.jpg"></div>
      <div class="inspector-selection__sticker" data-item-id="4"><img src="/pile/4.jpg"></div>
    `
    expect(loadedCardThumbSrc(4)).toMatch(/\/pile\/4\.jpg$/)
  })

  it('hands the ghost to the drag and removes it afterwards', () => {
    vi.useFakeTimers()
    const setDragImage = vi.fn()
    const event = {dataTransfer: {setDragImage}} as unknown as DragEvent
    expect(setSelectionDragImage(event, [
      {id: 1, src: null, fill: '#111', aspect: 1},
      {id: 2, src: null, fill: '#222', aspect: 1},
    ], 2)).toBe(true)
    expect(setDragImage).toHaveBeenCalledWith(expect.any(HTMLElement), expect.any(Number), expect.any(Number))
    expect(document.querySelector('.selection-drag-ghost')).not.toBeNull()
    vi.runAllTimers()
    expect(document.querySelector('.selection-drag-ghost')).toBeNull()
  })
})
