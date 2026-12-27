import {afterEach, expect, it, vi} from 'vitest'
import {createApp, nextTick, ref, type App} from 'vue'
import SettingsLibraryHealthGuide from './SettingsLibraryHealthGuide.vue'
import {settingsSectionQuery} from '@/utils/settingsNavigation'

const push = vi.hoisted(() => vi.fn())
const {stub, button} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  type Context = {slots: {default?: () => import('vue').VNode[]}}
  return {
    stub: {setup: (_props: unknown, {slots}: Context) => () => h('span', slots.default?.())},
    button: {setup: (_props: unknown, {slots}: Context) => () => h('button', slots.default?.())},
  }
})

vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: button}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: stub}))
vi.mock('vuetify/lib/components/VChip/index.mjs', () => ({VChip: stub}))
vi.mock('vuetify/lib/components/VProgressLinear/index.mjs', () => ({VProgressLinear: stub}))
vi.mock('vuetify/lib/components/VProgressCircular/index.mjs', () => ({VProgressCircular: stub}))

vi.mock('vue-i18n', async (importOriginal) => ({
  ...await importOriginal<typeof import('vue-i18n')>(),
  useI18n: () => ({t: (key: string) => key, locale: ref('en')}),
}))
vi.mock('vue-router', () => ({
  useRoute: () => ({query: {}}),
  useRouter: () => ({push}),
}))
vi.mock('@/services/typedApi', () => ({typedApi: {getHomeHealth: async () => ({data: {}})}}))
vi.mock('@/stores/settings', () => ({useSettingsStore: () => ({locale: 'en'})}))
vi.mock('@/services/formatUtils', () => ({getReadableFileSize: () => '0 B'}))
vi.mock('@/types/widgets', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/types/widgets')>()
  return {...actual, toHomeHealthUi: () => actual.emptyHomeHealthUi()}
})
vi.mock('@/composable/useLibraryHealthFixQueue', async (importOriginal) => ({
  ...await importOriginal<typeof import('@/composable/useLibraryHealthFixQueue')>(),
  useLibraryHealthFixQueue: () => ({
    state: ref({running: false, stage: null}),
    stagesFromHealth: () => [],
    stop: vi.fn(),
  }),
}))
vi.mock('@/composable/useHeavyTaskLock', () => ({useHeavyTaskLock: () => ({blocked: ref(false)})}))
vi.mock('@/components/app/HeavyTaskBlockedHint.vue', () => ({__esModule: true, default: {render: () => null}}))

let app: App | undefined

afterEach(() => {
  app?.unmount()
  app = undefined
  document.body.innerHTML = ''
})

it('links single-task steps directly to settings and keeps multi-task steps collapsible', async () => {
  const root = document.createElement('div')
  document.body.appendChild(root)
  app = createApp(SettingsLibraryHealthGuide)
  app.mount(root)
  const check = [...root.querySelectorAll('button')]
    .find((button) => button.textContent === 'home.widgets.health_run_check')!
  check.click()
  await vi.waitFor(() => expect(root.querySelector('#library-setup-phase-visuals')).not.toBeNull())

  const phase = (id: string) => root.querySelector<HTMLElement>(`#library-setup-phase-${id}`)!
  const visible = (id: string) =>
    root.querySelector<HTMLElement>(`#library-setup-phase-${id}-details`)!.style.display !== 'none'

  for (const id of ['visuals', 'search']) {
    expect(phase(id)).not.toBeNull()
    expect(phase(id).querySelector('.health-guide__phase-details')).toBeNull()
    expect(phase(id).querySelectorAll('.health-guide__task')).toHaveLength(0)
    expect(phase(id).querySelector('[aria-expanded]')).toBeNull()
  }
  for (const id of ['reliability', 'optional']) {
    expect(visible(id)).toBe(false)
    const toggle = phase(id).querySelector<HTMLButtonElement>('button.health-guide__phase-expand')!
    toggle.click()
    await nextTick()
    expect(visible(id)).toBe(true)
    expect(toggle.getAttribute('aria-expanded')).toBe('true')
  }
  expect(visible('reliability')).toBe(false)

  const destinations = {
    visuals: 'generate_video_images',
    reliability: 'oshash_backfill',
    search: 'clip_embedding_backfill',
    optional: 'detect_faces',
  }
  for (const [id, section] of Object.entries(destinations)) {
    push.mockClear()
    phase(id).querySelector<HTMLButtonElement>('button.health-guide__phase-link')!.click()
    expect(push).toHaveBeenCalledTimes(1)
    expect(push).toHaveBeenLastCalledWith({path: '/settings', query: settingsSectionQuery(section)})
  }
  expect(visible('reliability')).toBe(false)
  expect(visible('optional')).toBe(true)
  expect(root.querySelector('.mdi-chevron-right, .health-guide__task-chevron')).toBeNull()
  expect([...root.querySelectorAll('.health-guide__task, .health-guide__phase-chevron')]
    .some((element) => element.textContent?.includes('mdi-chevron-right'))).toBe(false)
  expect(phase('reliability').querySelector('.health-guide__phase-chevron')).not.toBeNull()

  push.mockClear()
  phase('visuals').querySelector<HTMLElement>('.health-guide__phase-hint')!.click()
  expect(push).toHaveBeenLastCalledWith({path: '/settings', query: settingsSectionQuery('generate_video_images')})

  phase('optional').querySelector<HTMLButtonElement>('.health-guide__task')!.click()
  expect(push).toHaveBeenLastCalledWith({path: '/settings', query: settingsSectionQuery('detect_faces')})
})