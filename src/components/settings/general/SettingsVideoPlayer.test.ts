import {afterEach, expect, it, vi} from 'vitest'
import {createApp, nextTick, type App} from 'vue'
import SettingsVideoPlayer from './SettingsVideoPlayer.vue'

const {stub, toggle, appStore} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {
    stub: {setup: (_: unknown, {slots}: any) => () => h('div', slots.default?.())},
    toggle: {props: ['option', 'hint', 'scope'], setup: (props: any) => () => h('p', {'data-option': props.option, 'data-scope': props.scope}, props.hint)},
    appStore: {isElectron: true},
  }
})
vi.mock('vuetify/lib/components/VSelect/index.mjs', () => ({VSelect: stub}))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: stub}))
vi.mock('@/components/ui/SettingsSwitch.vue', () => ({default: toggle}))
vi.mock('@/components/ui/SettingsCategoryDivider.vue', () => ({default: stub}))
vi.mock('@/components/ui/ButtonDocumentation.vue', () => ({default: stub}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/stores/settings', () => ({useSettingsStore: () => ({})}))
vi.mock('@/stores/app', () => ({useAppStore: () => appStore}))
vi.mock('@/services/settingsService', () => ({setOption: vi.fn()}))
vi.mock('@/services/notificationService', () => ({setNotification: vi.fn()}))
vi.mock('@/services/typedApi', () => ({typedApi: {}}))
vi.mock('@/services/transcodeService', () => ({fetchTranscodeCacheStats: async () => ({bytes: 0})}))

let app: App, host: HTMLDivElement
const setup = async (isElectron: boolean, mpvSupported?: boolean) => {
  appStore.isElectron = isElectron
  const target = window as unknown as {mpvAPI?: unknown}
  if (mpvSupported === undefined) delete target.mpvAPI
  else target.mpvAPI = {availability: async () => ({supported: mpvSupported})}
  host = document.createElement('div')
  app = createApp(SettingsVideoPlayer)
  app.config.globalProperties.$t = ((key: string) => key) as never
  app.mount(host)
  await new Promise(resolve => setTimeout(resolve, 0))
  await nextTick()
}
const option = (name: string) => host.querySelector<HTMLElement>(`[data-option="${name}"]`)
afterEach(() => { app.unmount(); delete (window as unknown as {mpvAPI?: unknown}).mpvAPI })

it('marks transcoding as in-app only when the separate window uses mpv', async () => {
  await setup(true, true)
  expect(option('transcodeUnsupportedFormats')?.dataset.scope).toContain('scope_in_app')
  expect(option('open_player_in_separate_window')?.textContent).toContain('open_separate_window_hint')
})

it('does not promise mpv on a computer without it', async () => {
  await setup(true, false)
  expect(option('transcodeUnsupportedFormats')?.dataset.scope).toBeUndefined()
  expect(option('open_player_in_separate_window')?.textContent).toContain('open_separate_window_html5_hint')
})

it('says in a browser where the system player opens', async () => {
  await setup(false)
  expect(option('open_player_in_separate_window')).toBeNull()
  expect(option('openUnsupportedVideoInSeparateWindow')).toBeNull()
  expect(option('openUnsupportedVideoInSystemPlayer')).not.toBeNull()
  expect(option('isPlayVideoInSystemPlayer')?.textContent).toContain('open_system_player_browser_hint')
})
