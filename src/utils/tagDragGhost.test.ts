import {afterEach, describe, expect, it, vi} from 'vitest'
import {buildTagDragGhost, setTagDragImage} from './tagDragGhost'

describe('tagDragGhost', () => {
  afterEach(() => {
    vi.useRealTimers()
    document.body.innerHTML = ''
  })

  it('returns null without tags', () => {
    expect(buildTagDragGhost([])).toBeNull()
  })

  it('renders name, icon, subtitle and tag color', () => {
    const ghost = buildTagDragGhost(
      [{name: 'Outdoor', icon: 'tree', color: 'rgb(255, 0, 0)'}],
      {subtitle: 'Places'},
    )!
    expect(ghost.querySelector('.tag-drag-ghost__name')?.textContent).toBe('Outdoor')
    expect(ghost.querySelector('.tag-drag-ghost__subtitle')?.textContent).toBe('Places')
    expect(ghost.querySelector('i')?.className).toBe('mdi mdi-tree')
    expect((ghost.querySelector('i')?.parentElement as HTMLElement).style.background).toBe('rgb(255, 0, 0)')
    expect(ghost.querySelector('.tag-drag-ghost__more')).toBeNull()
  })

  it('falls back to a tag icon and shows how many more tags are dragged', () => {
    const ghost = buildTagDragGhost([{name: 'A'}, {name: 'B'}, {name: 'C'}])!
    expect(ghost.querySelector('i')?.className).toBe('mdi mdi-tag')
    expect(ghost.querySelector('.tag-drag-ghost__subtitle')).toBeNull()
    expect(ghost.querySelector('.tag-drag-ghost__more')?.textContent).toBe('+2')
  })

  it('hands the ghost to the drag and removes it afterwards', () => {
    vi.useFakeTimers()
    const setDragImage = vi.fn()
    const event = {dataTransfer: {setDragImage}, currentTarget: null} as unknown as DragEvent
    expect(setTagDragImage(event, [{name: 'Tag'}])).toBe(true)
    expect(setDragImage).toHaveBeenCalledWith(expect.any(HTMLElement), 18, 18)
    expect(document.querySelector('.tag-drag-ghost')).not.toBeNull()
    vi.runAllTimers()
    expect(document.querySelector('.tag-drag-ghost')).toBeNull()
  })

  it('does nothing without setDragImage support', () => {
    const event = {dataTransfer: {}} as unknown as DragEvent
    expect(setTagDragImage(event, [{name: 'Tag'}])).toBe(false)
  })
})
