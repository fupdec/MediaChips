import {afterEach, expect, it, vi} from 'vitest'
import {createApp, nextTick, type App} from 'vue'
import SettingsUpscaleModels from './SettingsUpscaleModels.vue'

const {stub, catalog, tooltip} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {
    stub: {setup: (_: unknown, {slots}: any) => () => h('div', slots.default?.())},
    catalog: {props: {manage: Boolean, showDefaults: Boolean, compact: Boolean}, setup: (props: any, {slots}: any) => () => h('div', {
      'data-catalog': '',
      'data-compact': props.compact ? '1' : '0',
    }, slots.heading?.())},
    tooltip: {setup: (_: unknown, {slots}: any) => () => h('div', {'data-tooltip': ''}, [slots.activator?.({props: {}}), slots.default?.()])},
  }
})

vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: stub}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: stub}))
vi.mock('vuetify/lib/components/VAlert/index.mjs', () => ({VAlert: stub}))
vi.mock('vuetify/lib/components/VTooltip/index.mjs', () => ({VTooltip: tooltip}))
vi.mock('@/components/ui/SettingsSection.vue', () => ({default: stub}))
vi.mock('@/components/ui/SettingsCategoryDivider.vue', () => ({default: stub}))
vi.mock('@/components/dialogs/DialogConfirm.vue', () => ({default: stub}))
vi.mock('@/components/elements/UpscaleModelCatalogList.vue', () => ({default: catalog}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/services/shellService', () => ({openPath: vi.fn()}))
vi.mock('@/services/notificationService', () => ({setNotification: vi.fn()}))
vi.mock('@/services/upscaleCustomModels', () => ({
  CUSTOM_UPSCALE_ACCEPT: '.param,.bin,.zip',
  customUpscaleModels: {value: []},
  customUpscaleModelsDir: {value: '/models'},
  customUpscaleModelsLoaded: {value: true},
  customUpscaleProblemKey: (problem: string) => problem,
  formatModelSizeMb: (bytes: number) => bytes,
  importCustomUpscaleModels: vi.fn(),
  loadCustomUpscaleModels: vi.fn(async () => {}),
  removeCustomUpscaleModel: vi.fn(),
}))

let app: App, host: HTMLDivElement
afterEach(() => { app?.unmount(); host?.remove() })

it('keeps catalog and custom-model notes in hint tooltips and uses a compact catalog', async () => {
  host = document.createElement('div')
  document.body.append(host)
  app = createApp(SettingsUpscaleModels)
  app.mount(host)
  await new Promise(resolve => setTimeout(resolve, 0))
  await nextTick()

  expect(host.querySelector('[data-catalog]')?.getAttribute('data-compact')).toBe('1')
  const hints = [...host.querySelectorAll('[data-tooltip]')].map(node => node.textContent || '').join('\n')
  expect(hints).toContain('upscale_models.catalog_hint')
  expect(hints).toContain('upscale_models.hint')
  expect(hints).toContain('upscale_models.folder_hint')
  expect(hints).toContain('upscale_models.sources_hint')
  expect(host.textContent).toContain('/models')
  expect(host.querySelector('[aria-label="upscale_models.open_folder"]')).not.toBeNull()
  expect(host.querySelector('[aria-label="upscale_models.refresh"]')).not.toBeNull()
})
