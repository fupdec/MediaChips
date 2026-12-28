import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, ref} from 'vue'
import {appBarPanelShown} from './appBarPanels'
import {contentHeaderCover} from './contentHeader'
import {APP_BAR_LABELS_MIN_ROOM, appBarDeckHost, appBarButtonsRoom, toggleDeckPanel, useDeckControlsInAppBar, useDeckMenu} from './useDeckControlsInAppBar'

const HEADER = 52
const EXPLORER = 40
const COVER = 48

/** Sentinel position from the scroller top; every live edge reports against it like the browser does. */
let edges: Array<{offset: number; fire: (above: boolean) => void; last?: boolean}> = []
let position = 64
function report(edge: (typeof edges)[number]) {
  const above = position < edge.offset
  if (edge.last === above) return
  edge.last = above
  edge.fire(above)
}
async function scrollSentinelTo(top: number) {
  position = top
  for (const edge of [...edges]) report(edge)
  await nextTick()
}

vi.mock('@/utils/scrollEdge', () => ({
  observeScrollEdge: (_el: HTMLElement, offset: number, fire: (above: boolean) => void) => {
    const edge = {offset, fire}
    edges.push(edge)
    report(edge)
    return () => { edges = edges.filter(other => other !== edge) }
  },
}))

let cleanup: (() => void) | undefined

beforeEach(() => {
  edges = []
  position = 64
  contentHeaderCover.value = COVER
  appBarDeckHost.value = document.createElement('div')
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(function (this: HTMLElement) {
    return this.className === 'items-control-deck__fixed-part' ? EXPLORER : HEADER
  })
})
afterEach(() => {
  cleanup?.()
  contentHeaderCover.value = 0
  appBarDeckHost.value = null
  appBarButtonsRoom.value = 0
  vi.restoreAllMocks()
})

async function mount({explorer = false} = {}) {
  const enabled = ref(true)
  const panelOpen = ref(false)
  const closePanels = vi.fn()
  const sentinel = ref<HTMLElement | null>(null)
  let deck!: ReturnType<typeof useDeckControlsInAppBar>
  let menu!: ReturnType<typeof useDeckMenu>
  const Button = {setup() { menu = useDeckMenu(); return () => null }}
  const app = createApp({
    setup() {
      deck = useDeckControlsInAppBar({enabled: () => enabled.value, panelOpen: () => panelOpen.value, closePanels, sentinel})
      return () => [
        h('div', {ref: sentinel}),
        h('div', [
          h('div', {ref: deck.deckHeader}, [h(Button)]),
          explorer ? h('div', {class: 'items-control-deck__fixed-part'}) : null,
        ]),
      ]
    },
  })
  app.mount(document.createElement('div'))
  cleanup = () => app.unmount()
  await nextTick()
  await nextTick()
  return {deck, enabled, panelOpen, closePanels, menu}
}

it('moves the buttons at half of the header and returns them once all of it is visible', async () => {
  const {deck} = await mount()
  expect(deck.controlsInAppBar.value).toBe(false)
  await scrollSentinelTo(COVER - 20)
  expect(deck.controlsInAppBar.value).toBe(false)
  await scrollSentinelTo(COVER - 30)
  expect(deck.controlsInAppBar.value).toBe(true)
  // Small moves around the line change nothing.
  await scrollSentinelTo(COVER - 20)
  expect(deck.controlsInAppBar.value).toBe(true)
  await scrollSentinelTo(COVER)
  expect(deck.controlsInAppBar.value).toBe(false)
})

it('gives the buttons back after a jump that leaves the deck below the screen', async () => {
  const {deck} = await mount()
  await scrollSentinelTo(-5000)
  expect(deck.controlsInAppBar.value).toBe(true)
  await scrollSentinelTo(1500)
  expect(deck.controlsInAppBar.value).toBe(false)
})

it('keeps the buttons in the deck without an app bar or when switched off', async () => {
  const {deck, enabled} = await mount()
  await scrollSentinelTo(-500)
  const host = appBarDeckHost.value
  appBarDeckHost.value = null
  expect(deck.controlsInAppBar.value).toBe(false)
  appBarDeckHost.value = host
  enabled.value = false
  await nextTick()
  await nextTick()
  expect(deck.controlsInAppBar.value).toBe(false)
  expect(edges).toHaveLength(0)
})

it('shows a panel left open out of sight first, then toggles it', async () => {
  const {deck, panelOpen} = await mount()
  expect(deck.togglePanel(false)).toBe(true)
  expect(deck.togglePanel(true)).toBe(false)

  panelOpen.value = true
  await nextTick()
  await scrollSentinelTo(-500)
  expect(deck.panelsOnly.value).toBe(false)
  expect(deck.togglePanel(true)).toBe(true)
  expect(deck.panelsOnly.value).toBe(true)
  expect(deck.panelsOnly.value).toBe(true)
  expect(deck.togglePanel(true)).toBe(false)
})

it('shows only the panels and keeps the buttons in the app bar until the top is near', async () => {
  const {deck, panelOpen} = await mount()
  await scrollSentinelTo(-500)
  panelOpen.value = true
  await nextTick()
  expect(deck.panelsOnly.value).toBe(true)
  expect(deck.hiddenHeight.value).toBe(HEADER)

  panelOpen.value = false
  await nextTick()
  expect(deck.panelsOnly.value).toBe(false)
  expect(deck.controlsInAppBar.value).toBe(true)

  panelOpen.value = true
  await nextTick()
  await scrollSentinelTo(64)
  expect(deck.panelsOnly.value).toBe(false)
  expect(deck.controlsInAppBar.value).toBe(false)
  expect(deck.panelsOnly.value).toBe(false)

  // The panel went back into the deck: scrolling down again takes it away with the deck.
  await scrollSentinelTo(-500)
  expect(deck.panelsOnly.value).toBe(false)
})

it('hides the deck around the panels only when all of it is out of view', async () => {
  const {deck, panelOpen} = await mount({explorer: true})
  // The header is gone, the explorer row under it is still on the screen.
  await scrollSentinelTo(COVER - HEADER - 10)
  panelOpen.value = true
  await nextTick()
  expect(deck.controlsInAppBar.value).toBe(true)
  expect(deck.panelsOnly.value).toBe(false)
  // The panel is in view in its own place, so its button closes it.
  expect(deck.togglePanel(true)).toBe(false)

  await scrollSentinelTo(COVER - HEADER - EXPLORER - 1)
  expect(deck.panelsOnly.value).toBe(true)
  expect(deck.hiddenHeight.value).toBe(HEADER + EXPLORER)
  await scrollSentinelTo(COVER - HEADER - 10)
  expect(deck.panelsOnly.value).toBe(false)
  expect(deck.controlsInAppBar.value).toBe(true)
})

it('keeps the active state with whoever holds the buttons', async () => {
  const {deck, panelOpen} = await mount()
  // Opened in the deck, then scrolled away: nothing is active in the app bar.
  panelOpen.value = true
  await nextTick()
  expect(deck.panelActive(true)).toBe(true)
  await scrollSentinelTo(-500)
  expect(deck.panelActive(true)).toBe(false)

  // Taken over by the app bar, then handed back to the deck.
  deck.togglePanel(true)
  expect(deck.panelActive(true)).toBe(true)
  await scrollSentinelTo(64)
  expect(deck.controlsInAppBar.value).toBe(false)
  expect(deck.panelActive(true)).toBe(true)

  await scrollSentinelTo(-500)
  expect(deck.panelActive(true)).toBe(false)
})

it('opens another panel from the app bar without the one left in the deck', async () => {
  const {deck, panelOpen, closePanels} = await mount()
  panelOpen.value = true
  await nextTick()
  await scrollSentinelTo(-500)
  expect(deck.togglePanel(false)).toBe(true)
  expect(closePanels).toHaveBeenCalledOnce()
  expect(deck.panelsOnly.value).toBe(true)
})

it('closes an open sort or group menu when the buttons change hands, in both directions', async () => {
  const {menu} = await mount()
  menu.value = true
  await scrollSentinelTo(-500)
  expect(menu.value).toBe(false)

  menu.value = true
  await scrollSentinelTo(-900)
  expect(menu.value).toBe(true)
  await scrollSentinelTo(64)
  expect(menu.value).toBe(false)
  // Nothing pops open by itself on the way down again.
  await scrollSentinelTo(-500)
  expect(menu.value).toBe(false)
})

it('gives hotkeys the same toggle as the button and a plain one without a deck', async () => {
  const {deck, panelOpen} = await mount()
  panelOpen.value = true
  await nextTick()
  await scrollSentinelTo(-500)
  // Left open in the deck: the first press shows the panel, the second one closes it.
  expect(toggleDeckPanel(true)).toBe(true)
  expect(deck.panelsOnly.value).toBe(true)
  expect(toggleDeckPanel(true)).toBe(false)

  cleanup?.()
  cleanup = undefined
  expect(toggleDeckPanel(true)).toBe(false)
  expect(toggleDeckPanel(false)).toBe(true)
})

it('reports panels and menus only while they are opened from the app bar', async () => {
  const {panelOpen, menu} = await mount()
  panelOpen.value = true
  menu.value = true
  await nextTick()
  expect(appBarPanelShown.value).toBe(false)
  await scrollSentinelTo(-500)
  expect(appBarPanelShown.value).toBe(false)

  menu.value = true
  expect(appBarPanelShown.value).toBe(true)
  menu.value = false
  expect(appBarPanelShown.value).toBe(false)

  toggleDeckPanel(true)
  expect(appBarPanelShown.value).toBe(true)
  await scrollSentinelTo(64)
  expect(appBarPanelShown.value).toBe(false)

  await scrollSentinelTo(-500)
  menu.value = true
  cleanup?.()
  cleanup = undefined
  expect(appBarPanelShown.value).toBe(false)
})

it('labels the buttons only when the app bar has room for them', async () => {
  const {deck} = await mount()
  appBarButtonsRoom.value = APP_BAR_LABELS_MIN_ROOM
  expect(deck.labelsInAppBar.value).toBe(false)
  await scrollSentinelTo(-500)
  expect(deck.labelsInAppBar.value).toBe(true)
  appBarButtonsRoom.value = APP_BAR_LABELS_MIN_ROOM - 1
  expect(deck.labelsInAppBar.value).toBe(false)
})
