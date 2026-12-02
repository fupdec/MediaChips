import {describe, expect, it} from 'vitest'
import {
  anchorRectFromEvent,
  opaqueCardBackground,
  tagChipDetailWidth,
  tagDetailSourceFromMenu,
} from './contextMenuDetail'

describe('tagDetailSourceFromMenu', () => {
  it('builds a tag source from the chip tag row', () => {
    expect(tagDetailSourceFromMenu({id: 7, metaId: 3, name: 'Girls'}, 7))
      .toEqual({kind: 'tag', tagId: 7, metaId: 3, label: 'Girls'})
  })

  it('ignores rows that are not the target tag', () => {
    expect(tagDetailSourceFromMenu({id: 8, metaId: 3}, 7)).toBeNull()
    expect(tagDetailSourceFromMenu({id: 7}, 7)).toBeNull()
    expect(tagDetailSourceFromMenu({id: 7, metaId: 3}, null)).toBeNull()
    expect(tagDetailSourceFromMenu(null, 7)).toBeNull()
  })
})

describe('anchorRectFromEvent', () => {
  it('reads the box of the element the event is dispatched on', () => {
    const el = document.createElement('div')
    el.getBoundingClientRect = () => ({left: 10, top: 20, width: 30, height: 40} as DOMRect)
    let rect: ReturnType<typeof anchorRectFromEvent> = null
    el.addEventListener('contextmenu', (event) => {
      rect = anchorRectFromEvent(event)
    })
    el.dispatchEvent(new MouseEvent('contextmenu'))
    expect(rect).toEqual({left: 10, top: 20, width: 30, height: 40})
  })

  it('returns null outside dispatch or for an empty box', () => {
    expect(anchorRectFromEvent(new MouseEvent('contextmenu'))).toBeNull()
  })
})

describe('tagChipDetailWidth', () => {
  it('narrows the card for tall pictures and caps wide ones', () => {
    expect(tagChipDetailWidth(16 / 9)).toBe(340)
    expect(tagChipDetailWidth(1)).toBe(340)
    expect(tagChipDetailWidth(2 / 3)).toBe(240)
    expect(tagChipDetailWidth(0.8)).toBe(288)
    expect(tagChipDetailWidth(null)).toBe(340)
  })
})

describe('opaqueCardBackground', () => {
  it('keeps an opaque colour', () => {
    expect(opaqueCardBackground('rgb(245, 245, 250)')).toBe('rgb(245, 245, 250)')
  })

  it('uses the theme surface for a transparent card', () => {
    expect(opaqueCardBackground('rgba(0, 0, 0, 0)')).toBe('rgb(var(--v-theme-surface))')
    expect(opaqueCardBackground('transparent')).toBe('rgb(var(--v-theme-surface))')
    expect(opaqueCardBackground('')).toBe('rgb(var(--v-theme-surface))')
  })

  it('lays a tint over the theme surface', () => {
    expect(opaqueCardBackground('rgba(255, 0, 0, 0.09)'))
      .toBe('linear-gradient(rgba(255, 0, 0, 0.09), rgba(255, 0, 0, 0.09)), rgb(var(--v-theme-surface))')
  })
})
