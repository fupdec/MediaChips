import {afterEach, expect, it, vi} from 'vitest'
import {createApp, nextTick} from 'vue'
import DeckSortPicker from './DeckSortPicker.vue'
import {PICKER_PANEL_THRESHOLD, pickerOption} from '@/utils/pagePickerField'

const {narrow, h} = await vi.hoisted(async () => {
  const vue = await import('vue')
  return {narrow: vue.ref(false), h: vue.h}
})
vi.mock('vuetify', () => ({useDisplay: () => ({smAndDown: narrow})}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('vuetify/directives', () => ({Tooltip: {}}))

const {passthrough} = vi.hoisted(() => ({passthrough: (tag: string, cls: string) => ({
  inheritAttrs: false,
  setup: (_: unknown, {slots, attrs}: any) => () => h(tag, {class: [cls, attrs.class], onClick: attrs.onClick, disabled: attrs.disabled}, [
    slots.prepend?.(), slots.title?.(), slots.default?.(), slots.append?.(),
  ]),
})}))
vi.mock('vuetify/lib/components/VMenu/index.mjs', () => ({
  VMenu: {setup: (_: unknown, {slots}: any) => () => h('div', {class: 'v-menu'}, [slots.activator?.({props: {}}), slots.default?.()])},
}))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: passthrough('button', 'v-btn')}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: passthrough('i', 'v-icon')}))
vi.mock('vuetify/lib/components/VDivider/index.mjs', () => ({VDivider: passthrough('hr', 'v-divider')}))
vi.mock('vuetify/lib/components/VList/index.mjs', () => ({
  VList: passthrough('div', 'v-list'),
  VListItem: passthrough('div', 'v-list-item'),
  VListItemTitle: passthrough('span', 'v-list-item-title'),
  VListSubheader: passthrough('div', 'v-list-subheader'),
}))
vi.mock('@/components/elements/PagePickerField.vue', () => ({
  default: {
    props: ['modelValue', 'direction', 'hasDirection', 'placeholder'],
    setup: (props: any) => () => h('div', {
      class: 'page-picker-field',
      'data-value': props.modelValue,
      'data-direction': props.direction,
      'data-has-direction': String(props.hasDirection),
    }),
  },
}))
vi.mock('@/components/elements/PickerPanel.vue', () => ({
  default: {setup: (_: unknown, {slots}: any) => () => h('div', {class: 'picker-panel'}, slots['search-append']?.())},
}))

let cleanup: (() => void) | undefined
afterEach(() => {
  cleanup?.()
  narrow.value = false
})

const items = [pickerOption('newest', 'Newest', 'clock-outline'), pickerOption('title', 'Title')]

function mount(props: Record<string, unknown> = {}) {
  const onUpdate = vi.fn()
  const onToggle = vi.fn()
  const host = document.createElement('div')
  document.body.append(host)
  const app = createApp({
    render: () => h(DeckSortPicker, {
      modelValue: 'newest',
      items,
      'onUpdate:modelValue': onUpdate,
      onToggleDirection: onToggle,
      ...props,
    }),
  })
  app.mount(host)
  cleanup = () => { app.unmount(); host.remove() }
  return {host, onUpdate, onToggle}
}

it('renders the deck picker field on wide screens', () => {
  const {host} = mount({direction: 'desc', hasDirection: false})
  const field = host.querySelector('.page-picker-field')
  expect(field?.classList.contains('items-control-deck__sort')).toBe(true)
  expect(field?.getAttribute('data-direction')).toBe('desc')
  expect(field?.getAttribute('data-has-direction')).toBe('false')
  expect(host.querySelector('.v-menu')).toBeNull()
})

it('uses an icon menu on narrow screens and emits the picked option', async () => {
  narrow.value = true
  const {host, onUpdate, onToggle} = mount({direction: 'asc'})
  await nextTick()
  expect(host.querySelector('.page-picker-field')).toBeNull()
  expect(host.querySelector('.items-control-deck__sort-icon')).not.toBeNull()

  const entries = Array.from(host.querySelectorAll<HTMLElement>('.v-list-item'))
  // First entry flips the direction, the rest are the options.
  entries[0].click()
  expect(onToggle).toHaveBeenCalledOnce()
  entries[2].click()
  expect(onUpdate).toHaveBeenCalledWith('title')
})

it('puts the direction button into the search row of a long list', async () => {
  narrow.value = true
  const long = Array.from({length: PICKER_PANEL_THRESHOLD}, (_, i) => pickerOption(`o${i}`, `Option ${i}`))
  const {host, onToggle} = mount({direction: 'asc', items: long})
  await nextTick()
  host.querySelector<HTMLElement>('.picker-panel .deck-sort-picker__direction')!.click()
  expect(onToggle).toHaveBeenCalledOnce()
  cleanup?.()

  const plain = mount({items: long}).host
  expect(plain.querySelector('.picker-panel')).not.toBeNull()
  expect(plain.querySelector('.deck-sort-picker__direction')).toBeNull()
})

it('has no direction entry when the list has no direction', async () => {
  narrow.value = true
  const {host} = mount()
  await nextTick()
  expect(host.querySelectorAll('.v-list-item')).toHaveLength(items.length)
})

it('names the current option on the compact button only when labeled', () => {
  const label = ({host}: ReturnType<typeof mount>) => host.querySelector('.items-control-deck__sort-icon .deck-sort-picker__label')
  expect(label(mount({compact: true}))).toBeNull()
  cleanup?.()
  expect(label(mount({compact: true, labeled: true}))?.textContent).toBe('Newest')
})
