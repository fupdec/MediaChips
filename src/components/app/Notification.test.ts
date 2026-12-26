import {afterEach, expect, it, vi} from 'vitest'
import {createApp, h} from 'vue'
import {createPinia} from 'pinia'
import Notification from './Notification.vue'

vi.mock('vuetify/lib/components/VCard/index.mjs', () => ({
  VCard: {setup: (_: unknown, {slots}: any) => () => h('div', slots.default?.())},
}))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({
  VBtn: {setup: (_: unknown, {slots}: any) => () => h('button', slots.default?.())},
}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: {render: () => h('i')}}))
vi.mock('vuetify/lib/components/VProgressLinear/index.mjs', () => ({VProgressLinear: {render: () => h('div')}}))
vi.mock('vuetify/directives', () => ({Tooltip: {}}))

let cleanup: (() => void) | undefined
afterEach(() => cleanup?.())

function mount(notification: Record<string, unknown>) {
  const host = document.createElement('div')
  const app = createApp({render: () => h(Notification, {notification: {id: 1, timeout: 0, ...notification}})})
  app.config.globalProperties.$t = (key: string) => key
  app.use(createPinia()).mount(host)
  cleanup = () => app.unmount()
  return host
}

const duplicates = {title: 'Check finished', text: 'Cards to review: 6', shortText: 'Duplicates: 6'}

it('shows only the short line in a toast', () => {
  const host = mount(duplicates)
  expect(host.querySelector('.notification--compact')).not.toBeNull()
  expect(host.querySelector('.notification__title')?.textContent).toBe('Duplicates: 6')
  expect(host.querySelector('.notification__text')).toBeNull()
})

it('shows the details in the notifications list', () => {
  const host = mount({...duplicates, hidden: true})
  expect(host.querySelector('.notification--compact')).toBeNull()
  expect(host.querySelector('.notification__title')?.textContent).toBe('Check finished')
  expect(host.querySelector('.notification__text')?.textContent).toBe('Cards to review: 6')
})
