import {afterEach, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, ref} from 'vue'
import PageControlDeck from './PageControlDeck.vue'
import {appBarDeckHost} from '@/composable/useDeckControlsInAppBar'

vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({
  VIcon: {setup: (_: unknown, {slots}: any) => () => h('i', {class: 'v-icon'}, slots.default?.())},
}))
vi.mock('vuetify/lib/components/VProgressLinear/index.mjs', () => ({
  VProgressLinear: {setup: () => () => h('div', {class: 'v-progress-linear'})},
}))
vi.mock('vuetify/directives', () => ({Tooltip: {}}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))

vi.mock('vuetify', () => ({useDisplay: () => ({xs: ref(false)})}))

let cleanup: (() => void) | undefined
afterEach(() => {
  cleanup?.()
})

function mount(slots: Record<string, () => unknown> = {}, props: Record<string, unknown> = {}) {
  const host = document.createElement('div')
  document.body.append(host)
  const app = createApp({
    render: () => h(PageControlDeck, {icon: 'image-album', title: 'Galleries', id: 'deck', class: 'extra', ...props}, slots),
  })
  app.mount(host)
  cleanup = () => { app.unmount(); host.remove() }
  return host
}

it('renders the sentinel before the deck and passes attributes to the deck', () => {
  const host = mount()
  const [sentinel, deck] = Array.from(host.children)
  expect(sentinel.classList.contains('items-control-deck-sentinel')).toBe(true)
  expect(deck.id).toBe('deck')
  expect(deck.classList.contains('items-control-deck')).toBe(true)
  expect(deck.classList.contains('extra')).toBe(true)
  expect(sentinel.id).toBe('')
})

it('shows the icon with the mdi prefix and the title', () => {
  const host = mount()
  expect(host.querySelector('.items-page-header__icon')?.textContent).toBe('mdi-image-album')
  expect(host.querySelector('.items-page-header__name')?.textContent).toBe('Galleries')
})

it('renders badges, controls and sections only when given', () => {
  const empty = mount()
  expect(empty.querySelector('.items-page-header__badges')).toBeNull()
  expect(empty.querySelector('.items-control-deck__controls')).toBeNull()
  cleanup?.()

  const host = mount({
    badges: () => h('span', {class: 'badge'}, '12'),
    controls: () => h('button', {class: 'ctl'}, 'New'),
    default: () => h('div', {class: 'section'}),
  })
  expect(host.querySelector('.items-page-header__badges .badge')?.textContent).toBe('12')
  expect(host.querySelector('.items-control-deck__controls .ctl')).not.toBeNull()
  expect(host.querySelector('.items-control-deck__surface > .section')).not.toBeNull()
})

it('shows the progress bar only while loading', () => {
  expect(mount().querySelector('.v-progress-linear')).toBeNull()
  cleanup?.()
  expect(mount({}, {loading: true}).querySelector('.items-control-deck__surface > .v-progress-linear')).not.toBeNull()
})

it('opens a cut title in full on tap and cuts it again on the next one', async () => {
  const name = mount().querySelector<HTMLElement>('.items-page-header__name')!
  expect(name.classList.contains('text-truncate')).toBe(true)
  name.click()
  await nextTick()
  expect(name.classList.contains('text-truncate')).toBe(false)
  name.click()
  await nextTick()
  expect(name.classList.contains('text-truncate')).toBe(true)
})

it('hands the controls over to the app bar once the deck is scrolled away', async () => {
  // The deck watches several lines at once; a long scroll crosses all of them.
  const callbacks: Array<(entries: unknown[]) => void> = []
  const notify = (entries: unknown[]) => { for (const callback of callbacks) callback(entries) }
  vi.stubGlobal('IntersectionObserver', class {
    constructor(callback: (entries: unknown[]) => void) { callbacks.push(callback) }
    observe() {}
    disconnect() {}
  })
  const bar = document.createElement('div')
  appBarDeckHost.value = bar
  try {
    const host = mount({controls: () => h('button', {class: 'ctl'})}, {panelOpen: true})
    await nextTick()
    await nextTick()
    const button = host.querySelector('.ctl')
    notify([{isIntersecting: false, boundingClientRect: {top: -80, height: 50}, rootBounds: {top: 0}}])
    await nextTick()
    expect(bar.querySelector('.ctl')).toBe(button)
    expect(host.querySelector('.ctl')).toBeNull()

    notify([{isIntersecting: true, boundingClientRect: {top: 10, height: 50}, rootBounds: {top: 0}}])
    await nextTick()
    expect(host.querySelector('.items-control-deck__header .ctl')).toBe(button)
    expect(bar.children).toHaveLength(0)
  } finally {
    appBarDeckHost.value = null
    vi.unstubAllGlobals()
  }
})
