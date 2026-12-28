import {afterEach, describe, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, ref} from 'vue'
import {createPinia, setActivePinia} from 'pinia'
import {useNotificationsStore} from '@/stores/notifications'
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

describe('as an icon', () => {
  afterEach(() => vi.useRealTimers())

  function mountIcon(input: Record<string, unknown>) {
    vi.useFakeTimers()
    const pinia = createPinia()
    setActivePinia(pinia)
    const store = useNotificationsStore()
    store.setNotification(input)
    const micro = ref(true)
    const keepErrors = ref(false)
    const host = document.createElement('div')
    document.body.append(host)
    const app = createApp({render: () => h(Notification, {
      notification: store.notifications[0] as never,
      micro: micro.value,
      keepErrors: keepErrors.value,
      onExpand: () => { micro.value = false },
    })})
    app.config.globalProperties.$t = (key: string) => key
    app.use(pinia).mount(host)
    cleanup = () => { app.unmount(); host.remove() }
    return {host, micro, keepErrors, hidden: () => Boolean(store.notifications[0].hidden)}
  }

  it('is labelled with plain text and the progress', () => {
    const {host} = mountIcon({type: 'error', title: 'Failed', text: '<b>a</b> &amp; b<br>c', timeout: 0, progressPercent: 42})
    expect(host.querySelector('.notification')).toBeNull()
    expect(host.querySelector('.notification-icon')?.getAttribute('aria-label')).toBe('common.error · Failed · a & b c · 42%')
  })

  it('times out into the list like a toast', () => {
    const {hidden} = mountIcon({type: 'success', text: 'Done', timeout: 5000})
    vi.advanceTimersByTime(4500)
    expect(hidden()).toBe(false)
    vi.advanceTimersByTime(1000)
    expect(hidden()).toBe(true)
  })

  it('gives the full time to read after a click', async () => {
    const {host, hidden} = mountIcon({type: 'success', text: 'Done', timeout: 5000})
    vi.advanceTimersByTime(4000)
    host.querySelector('.notification-icon')!.dispatchEvent(new MouseEvent('click', {detail: 1}))
    await nextTick()
    expect(host.querySelector('.notification__text')?.textContent).toBe('Done')
    vi.advanceTimersByTime(4500)
    expect(hidden()).toBe(false)
    vi.advanceTimersByTime(1000)
    expect(hidden()).toBe(true)
  })

  it('moves the focus to the toast when opened by keyboard and waits until it leaves', async () => {
    const {host, hidden} = mountIcon({type: 'success', text: 'Done', timeout: 5000})
    const icon = host.querySelector<HTMLElement>('.notification-icon')!
    icon.focus()
    icon.click()
    await nextTick()
    const card = host.querySelector<HTMLElement>('.notification')!
    expect(document.activeElement).toBe(card)
    vi.advanceTimersByTime(20000)
    expect(hidden()).toBe(false)
    card.blur()
    await nextTick()
    vi.advanceTimersByTime(5500)
    expect(hidden()).toBe(true)
  })

  it('keeps an error until the panel is closed, then shows it for its full time', async () => {
    const {host, micro, keepErrors, hidden} = mountIcon({type: 'error', text: 'Failed', timeout: 5000})
    vi.advanceTimersByTime(3000)
    keepErrors.value = true
    await nextTick()
    vi.advanceTimersByTime(60000)
    expect(hidden()).toBe(false)
    micro.value = false
    keepErrors.value = false
    await nextTick()
    expect(host.querySelector('.notification')).not.toBeNull()
    vi.advanceTimersByTime(4500)
    expect(hidden()).toBe(false)
    vi.advanceTimersByTime(1000)
    expect(hidden()).toBe(true)
  })

  it('times out an error too once no panel is open, with its full time after one', async () => {
    const {keepErrors, hidden} = mountIcon({type: 'error', text: 'Failed', timeout: 5000})
    vi.advanceTimersByTime(3000)
    keepErrors.value = true
    await nextTick()
    vi.advanceTimersByTime(60000)
    keepErrors.value = false
    await nextTick()
    vi.advanceTimersByTime(4500)
    expect(hidden()).toBe(false)
    vi.advanceTimersByTime(1000)
    expect(hidden()).toBe(true)
  })
})
