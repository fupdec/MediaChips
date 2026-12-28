import {afterEach, describe, expect, it, vi} from 'vitest'
import {createApp, effectScope, h, nextTick, ref, type Ref} from 'vue'
import {createPinia, setActivePinia} from 'pinia'
import {trackAppBarPanel} from '@/composable/appBarPanels'
import * as vuetify from 'vuetify'
import * as browserLayout from '@/composable/useBrowserLayout'
import * as inspectorVisibility from '@/composable/useInspectorVisibility'
import * as dialogPresence from '@/composable/useDialogPresence'
import {useNotificationsStore} from '@/stores/notifications'
import {useReviewModeStore} from '@/stores/reviewMode'
import {useTasksStore} from '@/stores/tasks'
import NotificationsPool from './NotificationsPool.vue'

vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('./Notification.vue', () => ({default: {
  props: ['notification', 'micro'],
  emits: ['expand'],
  setup: (props: any, {emit}: any) => () => h('div', {
    class: props.micro ? 'icon' : 'toast',
    onClick: () => emit('expand'),
  }, props.notification.text),
}}))
vi.mock('@/composable/useDialogPresence', async () => {
  const {ref} = await import('vue')
  const dialogOpen = ref(false)
  return {dialogOpen, useDialogPresence: () => dialogOpen}
})
vi.mock('@/composable/useBrowserLayout', async () => {
  const {ref} = await import('vue')
  const showInspector = ref(true)
  return {showInspector, useBrowserLayout: () => ({showInspector})}
})
vi.mock('@/composable/useInspectorVisibility', async () => {
  const {ref} = await import('vue')
  const inspectorOpen = ref(false)
  return {inspectorOpen, useInspectorVisibility: () => ({inspectorOpen})}
})
vi.mock('@/composable/useNavigationLayout', async () => {
  const {ref} = await import('vue')
  return {useNavigationLayout: () => ({useBottomBar: ref(false)})}
})
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({
  VBtn: {setup: (_: unknown, {slots}: any) => () => h('button', slots.default?.())},
}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: {render: () => h('i')}}))
vi.mock('vuetify/directives', () => ({Tooltip: {}}))

vi.mock('vuetify', async () => {
  const {ref} = await import('vue')
  const xs = ref(false)
  return {xs, useDisplay: () => ({xs})}
})

let cleanup: (() => void) | undefined
afterEach(() => cleanup?.())

it('hides the running processes toast without removing the tasks', async () => {
  const pinia = createPinia()
  setActivePinia(pinia)
  const tasks = useTasksStore()
  tasks.list = [{id: '1', title: 'Scan'}, {id: '2', title: 'Previews'}] as typeof tasks.list

  const host = document.createElement('div')
  const app = createApp({render: () => h(NotificationsPool)})
  app.config.globalProperties.$t = (key: string) => key
  app.use(pinia).mount(host)
  cleanup = () => app.unmount()
  await nextTick()

  expect(host.querySelector('.task-summary')).not.toBeNull()
  host.querySelector<HTMLElement>('.task-summary__hide-btn')!.click()
  await vi.waitFor(() => expect(host.querySelector('.task-summary')).toBeNull())
  expect(tasks.list).toHaveLength(2)
})

describe('icons instead of toasts', () => {
  const xs = (vuetify as unknown as {xs: Ref<boolean>}).xs
  const dialogOpen = (dialogPresence as unknown as {dialogOpen: Ref<boolean>}).dialogOpen

  const showInspector = (browserLayout as unknown as {showInspector: Ref<boolean>}).showInspector
  const inspectorOpen = (inspectorVisibility as unknown as {inspectorOpen: Ref<boolean>}).inspectorOpen

  function mountPool() {
    const pinia = createPinia()
    setActivePinia(pinia)
    const app = createApp({render: () => h(NotificationsPool)})
    app.config.globalProperties.$t = (key: string) => key
    const host = document.createElement('div')
    app.use(pinia).mount(host)
    const open = ref(false)
    const scope = effectScope()
    scope.run(() => trackAppBarPanel(() => open.value))
    cleanup = () => { scope.stop(); app.unmount(); dialogOpen.value = false; xs.value = false; inspectorOpen.value = false; showInspector.value = true }
    const texts = (selector: string) => [...host.querySelectorAll(selector)]
      .filter(el => !el.closest('.toast-slide-leave-active'))
      .map(el => el.textContent)
    return {host, open, texts, store: useNotificationsStore(), tasks: useTasksStore()}
  }

  it('shows every notification as an icon in the pool, errors too', async () => {
    const {host, open, texts, store} = mountPool()
    store.setNotification({type: 'info', text: 'before'})
    store.setNotification({type: 'error', text: 'failed'})
    open.value = true
    store.setNotification({type: 'success', text: 'during'})
    await nextTick()

    expect(texts('.icon')).toEqual(['before', 'failed', 'during'])
    expect(texts('.toast')).toEqual([])
    expect(store.getNotificationsHidden).toEqual([])
    expect(host.querySelector('.notifications-pool--micro')).not.toBeNull()
    expect(document.documentElement.style.getPropertyValue('--notifications-micro-space')).not.toBe('')

    open.value = false
    await nextTick()
    expect(texts('.icon')).toEqual([])
    expect(texts('.toast')).toEqual(['before', 'failed'])
    expect(document.documentElement.style.getPropertyValue('--notifications-micro-space')).toBe('')
  })

  it('keeps full toasts beside a panel while the inspector is open', async () => {
    const {host, open, texts, store} = mountPool()
    store.setNotification({type: 'info', text: 'a'})
    inspectorOpen.value = true
    open.value = true
    await nextTick()
    expect(texts('.toast')).toEqual(['a'])
    expect(host.querySelector('.notifications-pool--bottom')).toBeNull()

    // A page without the inspector: its saved open state does not count.
    showInspector.value = false
    await nextTick()
    expect(texts('.icon')).toEqual(['a'])
  })

  it('expands one icon at a time and collapses it for the next panel', async () => {
    const {host, open, texts, store} = mountPool()
    store.setNotification({type: 'info', text: 'a'})
    store.setNotification({type: 'info', text: 'b'})
    open.value = true
    await nextTick()

    host.querySelectorAll<HTMLElement>('.icon')[1].click()
    await nextTick()
    expect(texts('.toast')).toEqual(['b'])
    host.querySelector<HTMLElement>('.icon')!.click()
    await nextTick()
    expect(texts('.toast')).toEqual(['a'])

    open.value = false
    await nextTick()
    open.value = true
    await nextTick()
    expect(texts('.icon')).toEqual(['a', 'b'])
  })

  it('keeps errors and the expanded notification out of the overflow', async () => {
    const {host, open, texts, store} = mountPool()
    open.value = true
    for (const text of ['1', '2', '3', '4', '5']) store.setNotification({type: 'info', text})
    await nextTick()
    expect(texts('.icon')).toEqual(['1', '2', '3', '4'])
    host.querySelectorAll<HTMLElement>('.icon')[3].click()
    store.setNotification({type: 'error', text: 'failed'})
    await nextTick()
    await nextTick()

    expect(texts('.toast')).toEqual(['4'])
    expect(texts('.icon')).toEqual(['1', '2', 'failed'])
    expect(host.querySelector('.notifications-pool__more')?.textContent).toContain('+2')
    host.querySelector<HTMLElement>('.notifications-pool__more')!.click()
    expect(store.show).toBe(true)
  })

  it('shows the running tasks as an icon that expands', async () => {
    const {host, open, tasks} = mountPool()
    open.value = true
    tasks.list = [{id: '1', title: 'Scan'}] as typeof tasks.list
    await nextTick()
    await nextTick()

    expect(host.querySelector('.task-summary')).toBeNull()
    const icon = host.querySelector<HTMLElement>('.notification-icon')!
    expect(icon.getAttribute('aria-label')).toBe('Scan · appbar.processStarted')
    icon.click()
    await nextTick()
    expect(host.querySelector('.task-summary')).not.toBeNull()
  })

  it('leaves dialogs and the review mode with full toasts', async () => {
    const {open, texts, store} = mountPool()
    store.setNotification({type: 'error', text: 'failed'})
    open.value = true
    dialogOpen.value = true
    await nextTick()
    expect(texts('.toast')).toEqual(['failed'])

    dialogOpen.value = false
    await nextTick()
    expect(texts('.icon')).toEqual(['failed'])

    useReviewModeStore().active = true
    await nextTick()
    expect(texts('.toast')).toEqual(['failed'])
  })

  it('always shows icons on a phone, at the bottom unless something covers the page', async () => {
    const {host, texts, open, store} = mountPool()
    xs.value = true
    store.setNotification({type: 'info', text: 'a'})
    store.setNotification({type: 'error', text: 'failed'})
    await nextTick()
    expect(texts('.icon')).toEqual(['a', 'failed'])
    expect(host.querySelector('.notifications-pool--bottom')).not.toBeNull()

    host.querySelector<HTMLElement>('.icon')!.click()
    await nextTick()
    expect(texts('.toast')).toEqual(['a'])

    open.value = true
    await nextTick()
    expect(texts('.icon')).toEqual(['a', 'failed'])

    dialogOpen.value = true
    await nextTick()
    expect(texts('.icon')).toEqual(['a', 'failed'])
    expect(host.querySelector('.notifications-pool--quiet')).not.toBeNull()
    expect(host.querySelector('.notifications-pool--bottom')).toBeNull()
  })
})
