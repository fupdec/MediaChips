import {beforeEach, describe, expect, it, vi} from 'vitest'
import type {PageItem} from '@/utils/pageItem'

const getContextMenu = vi.fn(() => [{name: 'Edit', type: 'item'}])
const useItemContextMenu = vi.fn(() => ({getContextMenu}))
const showContextMenu = vi.fn()

vi.mock('@/composable/ItemContextMenu', () => ({
  default: (...args: unknown[]) => useItemContextMenu(...args),
}))

vi.mock('@/stores/contextMenu', () => ({
  useContextMenu: () => ({showContextMenu}),
}))
vi.mock('@/stores/items', () => ({
  useItemsStore: () => ({selection: [1, 2, 3]}),
}))

describe('openItemContextMenu', () => {
  beforeEach(() => {
    getContextMenu.mockClear()
    useItemContextMenu.mockClear()
    showContextMenu.mockClear()
  })

  it('opens a single-item media menu at the cursor', async () => {
    const {openItemContextMenu} = await import('./openItemContextMenu')
    const item = {id: 42, name: 'Clip', path: '/a.mp4'} as PageItem
    const event = {
      preventDefault: vi.fn(),
      stopPropagation: vi.fn(),
      clientX: 120,
      clientY: 80,
    } as unknown as MouseEvent

    openItemContextMenu(event, item, 'media', null, false)

    expect(event.preventDefault).toHaveBeenCalled()
    expect(event.stopPropagation).toHaveBeenCalled()
    expect(useItemContextMenu).toHaveBeenCalledWith(
      item,
      'media',
      null,
      false,
      null,
      {singleItem: true},
    )
    expect(showContextMenu).toHaveBeenCalledWith({
      content: [{name: 'Edit', type: 'item'}],
      x: 120,
      y: 80,
      tagMeta: null,
      targetItemId: 42,
      detailMedia: item,
      anchorRect: null,
    })
  })

  it('passes tag meta through to the menu payload', async () => {
    const {openItemContextMenu} = await import('./openItemContextMenu')
    const item = {id: 7, name: 'Actor', metaId: 3} as PageItem
    const meta = {id: 3, name: 'People', type: 'array'} as never
    const event = {
      preventDefault: vi.fn(),
      stopPropagation: vi.fn(),
      clientX: 10,
      clientY: 20,
    } as unknown as MouseEvent

    openItemContextMenu(event, item, 'tag', meta)

    expect(useItemContextMenu).toHaveBeenCalledWith(
      item,
      'tag',
      meta,
      true,
      null,
      {singleItem: true},
    )
    expect(showContextMenu).toHaveBeenCalledWith(
      expect.objectContaining({
        // The tag row (not the category) goes to the menu so it can show the tag's card.
        tagMeta: {id: 7, metaId: 3, name: 'Actor'},
        targetItemId: 7,
        targetNestedTagId: 7,
      }),
    )
  })

  it('opens the selection menu for the inspector sticker pile', async () => {
    const {openSelectionPileContextMenu} = await import('./openItemContextMenu')
    const item = {id: 3, name: 'Clip', path: '/c.mp4'} as PageItem
    const event = {
      preventDefault: vi.fn(),
      stopPropagation: vi.fn(),
      clientX: 40,
      clientY: 50,
    } as unknown as MouseEvent

    openSelectionPileContextMenu(event, item, 'media')

    expect(useItemContextMenu).toHaveBeenCalledWith(item, 'media', null, true, null)
    expect(showContextMenu).toHaveBeenCalledWith({
      content: [{name: 'Edit', type: 'item'}],
      selectionCount: 3,
      x: 40,
      y: 50,
      tagMeta: null,
    })
  })
})
