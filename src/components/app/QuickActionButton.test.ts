import {expect, it, vi} from 'vitest'
import {createApp, h} from 'vue'
import QuickActionButton from './QuickActionButton.vue'

vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: {
  setup: (_: unknown, {slots}: any) => () => h('button', slots.default?.()),
}}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: {
  setup: (_: unknown, {slots}: any) => () => h('i', slots.default?.()),
}}))
vi.mock('vuetify/lib/components/VTooltip/index.mjs', () => ({VTooltip: {
  setup: (_: unknown, {slots}: any) => () => slots.activator?.({props: {}}),
}}))
vi.mock('vuetify/lib/components/VSpeedDial/index.mjs', () => ({VSpeedDial: {
  setup: (_: unknown, {slots}: any) => () => h('div', [slots.activator?.({props: {}}), slots.default?.()]),
}}))

vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({filters: {visible: false}})}))
vi.mock('@/stores/items', () => ({useItemsStore: () => ({isSelect: false})}))
vi.mock('@/stores/toolbar', () => ({useToolbarStore: () => ({appearance: {show: false}})}))
vi.mock('@/composable/useReviewModeLauncher', () => ({
  useReviewModeLauncher: () => ({openReviewMode: vi.fn()}),
}))

it('places the floating menu outside the contained scroll area and removes it on unmount', () => {
  const scrollArea = document.createElement('div')
  scrollArea.style.contain = 'layout paint style'
  document.body.append(scrollArea)
  const app = createApp(QuickActionButton)
  try {
    app.mount(scrollArea)
    const menu = document.querySelector('.speed-dial-container')
    expect(menu).not.toBeNull()
    expect(menu?.parentElement).toBe(document.body)
    expect(scrollArea.querySelector('.speed-dial-container')).toBeNull()
  } finally {
    app.unmount()
    scrollArea.remove()
  }
  expect(document.querySelector('.speed-dial-container')).toBeNull()
})
