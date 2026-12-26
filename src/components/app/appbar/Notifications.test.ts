import {createPinia, setActivePinia} from 'pinia'
import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createApp, nextTick, type App} from 'vue'
import {useNotificationsStore} from '@/stores/notifications'
import Notifications from './Notifications.vue'

const plain = vi.hoisted(() => async (tag: string, ...names: string[]) => {
  const {h} = await vi.importActual<typeof import('vue')>('vue')
  return Object.fromEntries(names.map(name => [name, {
    render(this: {$slots: {default?: () => never}}) { return h(tag, this.$slots.default?.()) },
  }]))
})
vi.mock('vuetify/lib/components/VAlert/index.mjs', () => plain('div', 'VAlert'))
vi.mock('vuetify/lib/components/VAvatar/index.mjs', () => plain('div', 'VAvatar'))
vi.mock('vuetify/lib/components/VBadge/index.mjs', () => plain('div', 'VBadge'))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => plain('button', 'VBtn'))
vi.mock('vuetify/lib/components/VCard/index.mjs', () => plain('div', 'VCard', 'VCardActions', 'VCardText'))
vi.mock('vuetify/lib/components/VChip/index.mjs', () => plain('span', 'VChip'))
vi.mock('vuetify/lib/components/VDivider/index.mjs', () => plain('hr', 'VDivider'))
vi.mock('vuetify/lib/components/VGrid/index.mjs', () => plain('div', 'VSpacer'))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => plain('i', 'VIcon'))
vi.mock('vuetify/lib/components/VImg/index.mjs', () => plain('div', 'VImg'))
vi.mock('vuetify/lib/components/VMenu/index.mjs', () => plain('div', 'VMenu'))
vi.mock('vuetify/lib/components/VProgressLinear/index.mjs', () => plain('div', 'VProgressLinear'))
vi.mock('vuetify/lib/components/VTooltip/index.mjs', () => plain('div', 'VTooltip'))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/services/typedApi/copyDiscovery', () => ({copyDiscoveryApi: {activity: async () => ({data: []})}}))
vi.mock('@/composable/useDuplicatesOnAddEvents', async () => {
  const {ref} = await vi.importActual<typeof import('vue')>('vue')
  return {useDuplicatesOnAddEvents: () => ({
    visible: ref(false), status: ref(null), progress: ref(null), busy: ref(false), failed: ref(false), control: vi.fn(),
  })}
})
vi.mock('@/composable/useBackgroundTasksSync', () => ({useBackgroundTasksSync: vi.fn()}))
vi.mock('@/services/deviceDownloads', () => ({listenDeviceDownloads: () => () => {}}))
vi.mock('@/services/originalJobTracker', () => ({resumeOriginalJobs: vi.fn()}))
vi.mock('@/services/videoUpscaleJobs', () => ({resumeUpscaleJobs: vi.fn()}))
vi.mock('@/services/desktopChrome', () => ({maybeShowOsNotification: vi.fn(), scheduleDesktopChromeSync: vi.fn()}))
vi.mock('@mediachips/plugin-adult/stores/sceneScraper', () => ({useSceneScraperStore: () => ({})}))
vi.mock('@mediachips/plugin-adult/stores/scraper', () => ({useScraperStore: () => ({})}))
vi.mock('@/components/app/Notification.vue', () => ({default: {render: () => null}}))
vi.mock('@/components/dialogs/DialogChangeHistory.vue', async () => {
  const {h} = await vi.importActual<typeof import('vue')>('vue')
  // Vue unwraps the lazily imported module only when it is marked as one.
  return {__esModule: true, default: {
    props: ['modelValue'],
    render(this: {modelValue: boolean}) { return h('div', {class: 'history', 'data-open': String(this.modelValue)}) },
  }}
})

const historyButton = '[data-testid="notifications-change-history"]'
let app: App
let host: HTMLElement

beforeEach(() => {
  const pinia = createPinia()
  setActivePinia(pinia)
  host = document.createElement('div')
  app = createApp(Notifications)
  app.use(pinia)
  app.mount(host)
})
afterEach(() => app.unmount())

it('opens the change history from the empty panel', async () => {
  const store = useNotificationsStore()
  store.show = true
  await nextTick()
  expect(host.querySelector('.history')).toBeNull()

  host.querySelector<HTMLElement>(historyButton)!.click()
  await vi.waitFor(() => expect(host.querySelector('.history')?.getAttribute('data-open')).toBe('true'))
  expect(store.show).toBe(false)
})

it('offers the history only while there are no notifications', async () => {
  useNotificationsStore().setNotification({type: 'info', text: 'Done', hidden: true})
  await nextTick()
  expect(host.querySelector(historyButton)).toBeNull()
})
