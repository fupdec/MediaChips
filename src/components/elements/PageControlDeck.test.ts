import {afterEach, expect, it, vi} from 'vitest'
import {computed, createApp, h, nextTick, ref} from 'vue'
import PageControlDeck from './PageControlDeck.vue'

vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({
  VIcon: {setup: (_: unknown, {slots}: any) => () => h('i', {class: 'v-icon'}, slots.default?.())},
}))
vi.mock('vuetify/lib/components/VProgressLinear/index.mjs', () => ({
  VProgressLinear: {setup: () => () => h('div', {class: 'v-progress-linear'})},
}))
vi.mock('vuetify/directives', () => ({Tooltip: {}}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))

const sticky = ref(true)
const toggle = vi.fn()
vi.mock('@/composable/useStickyControlDeck', () => ({
  useStickyControlDeck: () => ({
    controlDeckSentinel: ref(null),
    controlDeckClass: computed(() => ({'items-control-deck--static': !sticky.value})),
    stickyControlDeck: sticky,
    toggleStickyControlDeck: toggle,
  }),
}))

let cleanup: (() => void) | undefined
afterEach(() => {
  cleanup?.()
  sticky.value = true
  toggle.mockReset()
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

it('toggles the sticky mode from the pin button', () => {
  const host = mount()
  const pin = host.querySelector<HTMLButtonElement>('.items-control-deck__sticky-pin')
  expect(pin?.getAttribute('aria-pressed')).toBe('true')
  pin?.click()
  expect(toggle).toHaveBeenCalledOnce()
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
