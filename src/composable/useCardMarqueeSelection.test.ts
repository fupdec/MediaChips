import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, ref, type App} from 'vue'
import {createPinia, setActivePinia} from 'pinia'
import {useItemsStore} from '@/stores/items'
import {useFsBrowseSelection} from '@/stores/fsBrowseSelection'
import {useFoldersBrowserFocus} from './useFoldersBrowserFocus'
import {useCardMarqueeSelection} from './useCardMarqueeSelection'

vi.mock('@/stores/app', () => ({useAppStore: () => ({mediaTypes: []})}))
vi.mock('@/stores/player', () => ({usePlayerStore: () => ({active: false})}))
vi.mock('@/stores/contextMenu', () => ({useContextMenu: () => ({show: false})}))
vi.mock('@/utils/keyboardTarget', () => ({isBlockingOverlayOpen: () => false}))
vi.mock('@/composable/contentHeader', () => ({contentHeaderCover: {value: 0}}))

let app: App | null = null
let host: HTMLElement
let root: HTMLElement
let scroller: HTMLElement

function rect(left: number, top: number, right: number, bottom: number): DOMRect {
  return {
    x: left,
    y: top,
    left,
    top,
    right,
    bottom,
    width: right - left,
    height: bottom - top,
    toJSON: () => ({}),
  } as DOMRect
}

function mountMarquee(surface: 'items' | 'folders' = 'items') {
  const enabled = ref(true)
  app = createApp({
    setup() {
      useCardMarqueeSelection({root: ref(root), enabled, surface})
      return () => h('div')
    },
  })
  app.mount(host)
  return enabled
}

function pointer(type: string, x: number, y: number, extras: PointerEventInit = {}) {
  return new PointerEvent(type, {
    bubbles: true,
    cancelable: true,
    pointerId: 1,
    pointerType: 'mouse',
    button: 0,
    clientX: x,
    clientY: y,
    ...extras,
  })
}

beforeEach(() => {
  setActivePinia(createPinia())
  useFoldersBrowserFocus().clearFocus()
  host = document.createElement('div')
  scroller = document.createElement('div')
  scroller.className = 'main-scroll'
  scroller.getBoundingClientRect = () => rect(0, 0, 400, 400)
  root = document.createElement('div')
  root.className = 'items-layout-container'
  root.innerHTML = `
    <div class="items-page-grid card-grid">
      <div class="gap" style="width:40px;height:40px"></div>
      <div class="item" data-item-id="1"></div>
      <div class="item" data-item-id="2"></div>
      <div class="item" data-item-id="3"></div>
    </div>
  `
  const cards = [...root.querySelectorAll<HTMLElement>('.item')]
  cards[0].getBoundingClientRect = () => rect(50, 50, 140, 140)
  cards[1].getBoundingClientRect = () => rect(150, 50, 240, 140)
  cards[2].getBoundingClientRect = () => rect(50, 160, 140, 250)
  scroller.append(root)
  document.body.append(host, scroller)

  const store = useItemsStore()
  store.itemsOnPage = [{id: 1}, {id: 2}, {id: 3}]
})

afterEach(() => {
  app?.unmount()
  app = null
  host.remove()
  scroller.remove()
  document.body.classList.remove('is-card-marquee')
})

describe('useCardMarqueeSelection', () => {
  it('selects cards inside a drag on empty grid space', async () => {
    mountMarquee()
    await nextTick()
    const gap = root.querySelector('.gap')!
    gap.dispatchEvent(pointer('pointerdown', 10, 10))
    window.dispatchEvent(pointer('pointermove', 160, 90))
    window.dispatchEvent(pointer('pointerup', 160, 90))

    const store = useItemsStore()
    expect(store.isSelect).toBe(true)
    expect(store.selection).toEqual([1, 2])
    expect(store.selected_last).toBe(2)
    expect(store.selectionAnchor).toBe(2)
    expect(store.selectionTrail).toEqual([1, 2])
  })

  it('puts the cursor on the card a reverse drag reached last', async () => {
    mountMarquee()
    await nextTick()
    scroller.dispatchEvent(pointer('pointerdown', 250, 90))
    window.dispatchEvent(pointer('pointermove', 60, 90))
    window.dispatchEvent(pointer('pointerup', 60, 90))

    const store = useItemsStore()
    expect(store.selection).toEqual([1, 2])
    expect(store.selected_last).toBe(1)
    expect(store.selectionTrail).toEqual([2, 1])
  })

  it('inverts hits when Cmd/Ctrl joins the drag', async () => {
    const store = useItemsStore()
    store.selection = [1, 3]
    store.isSelect = true
    mountMarquee()
    await nextTick()
    root.querySelector('.gap')!.dispatchEvent(pointer('pointerdown', 10, 10))
    window.dispatchEvent(pointer('pointermove', 160, 90))
    expect(store.selection).toEqual([1, 2])
    window.dispatchEvent(pointer('pointermove', 160, 90, {ctrlKey: true}))
    expect(store.selection).toEqual([3, 2])
    window.dispatchEvent(pointer('pointerup', 160, 90, {ctrlKey: true}))
    expect(store.selection).toEqual([3, 2])
  })

  it('holds other shortcuts until the marquee drag ends', async () => {
    mountMarquee()
    await nextTick()
    root.querySelector('.gap')!.dispatchEvent(pointer('pointerdown', 10, 10))
    window.dispatchEvent(pointer('pointermove', 160, 90))
    const arrow = new KeyboardEvent('keydown', {key: 'ArrowRight', code: 'ArrowRight', cancelable: true})
    window.dispatchEvent(arrow)
    expect(arrow.defaultPrevented).toBe(true)
    window.dispatchEvent(pointer('pointerup', 160, 90))
  })

  it('inverts already selected cards when Cmd/Ctrl is held', async () => {
    const store = useItemsStore()
    store.selection = [1, 3]
    store.isSelect = true
    mountMarquee()
    await nextTick()
    root.querySelector('.gap')!.dispatchEvent(pointer('pointerdown', 10, 10, {ctrlKey: true}))
    window.dispatchEvent(pointer('pointermove', 160, 90, {ctrlKey: true}))
    window.dispatchEvent(pointer('pointerup', 160, 90, {ctrlKey: true}))
    expect(store.selection).toEqual([3, 2])
  })

  it('does not start a drag from a card or a tag chip on it', async () => {
    const store = useItemsStore()
    store.selection = [3]
    store.isSelect = true
    const card = root.querySelector<HTMLElement>('.item')!
    const chip = document.createElement('span')
    chip.className = 'nested-tag-chip-wrap'
    chip.draggable = true
    card.append(chip)
    mountMarquee()
    await nextTick()

    card.dispatchEvent(pointer('pointerdown', 60, 60))
    window.dispatchEvent(pointer('pointermove', 200, 90))
    window.dispatchEvent(pointer('pointerup', 200, 90))
    expect(store.selection).toEqual([3])

    chip.dispatchEvent(pointer('pointerdown', 70, 70))
    const drag = new Event('dragstart', {bubbles: true, cancelable: true})
    chip.dispatchEvent(drag)
    expect(drag.defaultPrevented).toBe(false)
    window.dispatchEvent(pointer('pointermove', 200, 90))
    window.dispatchEvent(pointer('pointerup', 200, 90))
    expect(store.selection).toEqual([3])
  })

  it('restores the previous selection when Escape cancels a drag', async () => {
    const store = useItemsStore()
    store.selection = [3]
    store.isSelect = true
    mountMarquee()
    await nextTick()

    root.querySelector('.gap')!.dispatchEvent(pointer('pointerdown', 10, 10))
    window.dispatchEvent(pointer('pointermove', 160, 90))
    expect(store.selection).toEqual([1, 2])
    window.dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape', cancelable: true}))
    expect(store.selection).toEqual([3])
    expect(store.isSelect).toBe(true)
  })

  it('clears the selection on a short empty click and keeps select mode', async () => {
    const store = useItemsStore()
    store.selection = [1, 2]
    store.isSelect = true
    store.selected_last = 2
    store.selectionAnchor = 1
    mountMarquee()
    await nextTick()
    root.querySelector('.gap')!.dispatchEvent(pointer('pointerdown', 10, 10))
    window.dispatchEvent(pointer('pointerup', 10, 10))
    expect(store.selection).toEqual([])
    expect(store.isSelect).toBe(true)
    expect(store.selected_last).toBe(null)
    expect(store.selectionAnchor).toBe(null)
  })

  it('does not clear the selection on a short empty click outside select mode', async () => {
    const store = useItemsStore()
    store.selection = [3]
    store.isSelect = false
    mountMarquee()
    await nextTick()
    root.querySelector('.gap')!.dispatchEvent(pointer('pointerdown', 10, 10))
    window.dispatchEvent(pointer('pointerup', 10, 10))
    expect(store.selection).toEqual([3])
    expect(store.isSelect).toBe(false)
  })

  it('replaces a select-all set that includes items outside the page', async () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 1}, {id: 2}, {id: 3}]
    store.totalFiltered = 4
    store.selection = [1, 2, 3, 9]
    store.isSelect = true
    mountMarquee()
    await nextTick()
    root.querySelector('.gap')!.dispatchEvent(pointer('pointerdown', 10, 10))
    window.dispatchEvent(pointer('pointermove', 60, 90))
    window.dispatchEvent(pointer('pointerup', 60, 90))
    expect(store.selection).toEqual([1])
    expect(store.isSelect).toBe(true)
  })

  it('does not clear the selection when a marquee drag finishes', async () => {
    const store = useItemsStore()
    store.selection = [3]
    store.isSelect = true
    mountMarquee()
    await nextTick()
    root.querySelector('.gap')!.dispatchEvent(pointer('pointerdown', 10, 10))
    window.dispatchEvent(pointer('pointermove', 160, 90))
    window.dispatchEvent(pointer('pointerup', 160, 90))
    expect(store.selection).toEqual([1, 2])
    expect(store.isSelect).toBe(true)
  })

  it('does not clear the selection when the pointer is cancelled', async () => {
    const store = useItemsStore()
    store.selection = [1, 2]
    store.isSelect = true
    mountMarquee()
    await nextTick()
    root.querySelector('.gap')!.dispatchEvent(pointer('pointerdown', 10, 10))
    window.dispatchEvent(pointer('pointercancel', 10, 10))
    expect(store.selection).toEqual([1, 2])
    expect(store.isSelect).toBe(true)
  })

  it('does not start a drag from a control', async () => {
    const button = document.createElement('button')
    button.type = 'button'
    root.append(button)
    mountMarquee()
    await nextTick()
    button.dispatchEvent(pointer('pointerdown', 10, 10))
    window.dispatchEvent(pointer('pointermove', 160, 90))
    window.dispatchEvent(pointer('pointerup', 160, 90))
    expect(useItemsStore().selection).toEqual([])
  })

  it('selects masonry cards from a drag in a column gap', async () => {
    root.innerHTML = `
      <div class="items-page-grid items-masonry-grid masonry-grid">
        <div class="masonry-column">
          <div class="gap"></div>
          <div class="item" data-item-id="1"></div>
          <div class="item" data-item-id="2"></div>
        </div>
        <div class="masonry-column">
          <div class="item" data-item-id="3"></div>
        </div>
      </div>
    `
    const cards = [...root.querySelectorAll<HTMLElement>('.item')]
    cards[0].getBoundingClientRect = () => rect(50, 50, 140, 140)
    cards[1].getBoundingClientRect = () => rect(50, 160, 140, 250)
    cards[2].getBoundingClientRect = () => rect(150, 50, 240, 180)
    mountMarquee()
    await nextTick()
    root.querySelector('.gap')!.dispatchEvent(pointer('pointerdown', 10, 10))
    window.dispatchEvent(pointer('pointermove', 160, 90))
    window.dispatchEvent(pointer('pointerup', 160, 90))
    expect(useItemsStore().selection).toEqual([1, 3])
  })

  it('selects folder, media and pending tiles from one marquee', async () => {
    const store = useItemsStore()
    const fs = useFsBrowseSelection()
    fs.gridEntries = [
      {kind: 'folder', path: '/a', name: 'a'},
      {kind: 'media', id: 3},
      {kind: 'fs-file', path: '/new.mp4', name: 'new.mp4'},
    ]
    root.innerHTML = `
      <div class="items-page-grid">
        <div class="gap"></div>
        <button class="folder-browse-tile" data-folder-path="/a"></button>
        <div class="item" data-item-id="3"></div>
        <button class="folder-pending-tile" data-pending-path="/new.mp4"></button>
      </div>
    `
    root.querySelector<HTMLElement>('[data-folder-path]')!.getBoundingClientRect = () => rect(20, 20, 80, 80)
    root.querySelector<HTMLElement>('[data-item-id]')!.getBoundingClientRect = () => rect(90, 20, 150, 80)
    root.querySelector<HTMLElement>('[data-pending-path]')!.getBoundingClientRect = () => rect(160, 20, 220, 80)
    mountMarquee('folders')
    await nextTick()
    root.querySelector('.gap')!.dispatchEvent(pointer('pointerdown', 10, 10))
    window.dispatchEvent(pointer('pointermove', 200, 70))
    window.dispatchEvent(pointer('pointerup', 200, 70))
    expect(store.selection).toEqual([3])
    expect(fs.selectedEntries.map(entry => entry.path)).toEqual(['/a', '/new.mp4'])
    expect(store.isSelect).toBe(true)
    expect(useFoldersBrowserFocus().focused.value).toEqual({kind: 'pending', path: '/new.mp4'})
  })

  it('restores folder and media selection when Escape cancels a folder marquee', async () => {
    const store = useItemsStore()
    const fs = useFsBrowseSelection()
    store.selection = [9]
    store.isSelect = true
    fs.gridEntries = [
      {kind: 'folder', path: '/a', name: 'a'},
      {kind: 'media', id: 3},
    ]
    fs.setSelectedEntries([{kind: 'folder', path: '/keep', name: 'keep'}])
    useFoldersBrowserFocus().setFocus({kind: 'folder', path: '/keep'})
    root.innerHTML = `
      <div class="items-page-grid">
        <div class="gap"></div>
        <button class="folder-browse-tile" data-folder-path="/a"></button>
        <div class="item" data-item-id="3"></div>
      </div>
    `
    root.querySelector<HTMLElement>('[data-folder-path]')!.getBoundingClientRect = () => rect(20, 20, 80, 80)
    root.querySelector<HTMLElement>('[data-item-id]')!.getBoundingClientRect = () => rect(90, 20, 150, 80)
    mountMarquee('folders')
    await nextTick()
    root.querySelector('.gap')!.dispatchEvent(pointer('pointerdown', 10, 10))
    window.dispatchEvent(pointer('pointermove', 140, 70))
    expect(store.selection).toEqual([9, 3])
    expect(fs.selectedEntries.map(entry => entry.path)).toEqual(['/keep', '/a'])
    window.dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape', cancelable: true}))
    expect(store.selection).toEqual([9])
    expect(fs.selectedEntries.map(entry => entry.path)).toEqual(['/keep'])
    expect(store.isSelect).toBe(true)
    expect(useFoldersBrowserFocus().focused.value).toEqual({kind: 'folder', path: '/keep'})
  })

  it('inverts folder and media tiles when Cmd/Ctrl is held', async () => {
    const store = useItemsStore()
    const fs = useFsBrowseSelection()
    store.selection = [3]
    store.isSelect = true
    fs.gridEntries = [
      {kind: 'folder', path: '/a', name: 'a'},
      {kind: 'media', id: 3},
    ]
    fs.setSelectedEntries([{kind: 'folder', path: '/a', name: 'a'}])
    root.innerHTML = `
      <div class="items-page-grid">
        <div class="gap"></div>
        <button class="folder-browse-tile" data-folder-path="/a"></button>
        <div class="item" data-item-id="3"></div>
      </div>
    `
    root.querySelector<HTMLElement>('[data-folder-path]')!.getBoundingClientRect = () => rect(20, 20, 80, 80)
    root.querySelector<HTMLElement>('[data-item-id]')!.getBoundingClientRect = () => rect(90, 20, 150, 80)
    mountMarquee('folders')
    await nextTick()
    root.querySelector('.gap')!.dispatchEvent(pointer('pointerdown', 10, 10, {ctrlKey: true}))
    window.dispatchEvent(pointer('pointermove', 140, 70, {ctrlKey: true}))
    window.dispatchEvent(pointer('pointerup', 140, 70, {ctrlKey: true}))
    expect(store.selection).toEqual([])
    expect(fs.selectedEntries).toEqual([])
    expect(store.isSelect).toBe(true)
  })

  it('selects virtual cards that are not mounted', async () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 1}, {id: 2}, {id: 3}, {id: 4}]
    root.innerHTML = `
      <div class="items-page-grid items-virtual-grid card-grid"
        data-column-count="2"
        data-row-height="100"
        data-window-start="0"
        style="--card-width: 90px; column-gap: 10px; row-gap: 10px;">
        <div class="gap"></div>
        <div class="item" data-item-id="1"></div>
        <div class="item" data-item-id="2"></div>
      </div>
    `
    const grid = root.querySelector<HTMLElement>('.items-virtual-grid')!
    grid.getBoundingClientRect = () => rect(0, 0, 200, 200)
    const cards = [...root.querySelectorAll<HTMLElement>('.item')]
    cards[0].getBoundingClientRect = () => rect(0, 0, 90, 90)
    cards[1].getBoundingClientRect = () => rect(100, 0, 190, 90)
    mountMarquee()
    await nextTick()
    root.querySelector('.gap')!.dispatchEvent(pointer('pointerdown', 10, 120))
    window.dispatchEvent(pointer('pointermove', 180, 180))
    window.dispatchEvent(pointer('pointerup', 180, 180))
    expect(store.selection).toEqual([3, 4])
    expect(store.isSelect).toBe(true)
  })

  it('does not clear the selection when clicking a control in select mode', async () => {
    const store = useItemsStore()
    store.selection = [1]
    store.isSelect = true
    const button = document.createElement('button')
    button.type = 'button'
    root.append(button)
    mountMarquee()
    await nextTick()
    button.dispatchEvent(pointer('pointerdown', 10, 10))
    window.dispatchEvent(pointer('pointerup', 10, 10))
    expect(store.selection).toEqual([1])
    expect(store.isSelect).toBe(true)
  })
})
