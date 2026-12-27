import {afterEach, expect, it, vi} from 'vitest'
import {createApp, nextTick, type App} from 'vue'
import SettingsMetadataTransfer from './SettingsMetadataTransfer.vue'

const {open, showDocumentation} = await vi.hoisted(async () => {
  const {vi} = await import('vitest')
  return {open: vi.fn(), showDocumentation: vi.fn()}
})

vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string, params?: {action?: string}) => params?.action ? `${key} ${params.action}` : key})}))
vi.mock('@/composable/appShell', () => ({useAppShell: () => ({showDocumentation})}))
vi.mock('@/components/dialogs/DialogMetadataTransfer.vue', async () => {
  const {h} = await import('vue')
  return {__esModule: true, default: {setup: (_: unknown, {slots}: any) => () => h('div', slots.activator?.({open}))}}
})
vi.mock('vuetify/lib/components/VBtn/index.mjs', async () => {
  const {h} = await import('vue')
  return {default: {}, VBtn: {props: ['to'], setup: (props: any, {slots}: any) => () => h('button', {'data-to': props.to}, slots.default?.())}}
})
vi.mock('vuetify/lib/components/VIcon/index.mjs', async () => {
  const {h} = await import('vue')
  return {VIcon: {setup: () => () => h('i')}}
})

let app: App | undefined
let host: HTMLDivElement
afterEach(() => {
  app?.unmount()
  host?.remove()
  vi.clearAllMocks()
})

it('shows transfer options and opens import, the library and documentation', async () => {
  host = document.createElement('div')
  document.body.append(host)
  app = createApp(SettingsMetadataTransfer)
  app.mount(host)
  await vi.waitFor(() => expect(host.textContent).toContain('metadata_transfer.settings_import_action'))
  await nextTick()

  expect(host.textContent).toContain('metadata_transfer.settings_selection_hint metadata_transfer.title')
  expect(host.textContent).toContain('XMP')
  expect(host.textContent).toContain('NFO')

  const buttons = [...host.querySelectorAll('button')]
  buttons.find(button => button.textContent?.includes('metadata_transfer.settings_import_action'))!.click()
  expect(open).toHaveBeenCalledOnce()

  expect(host.querySelector('[data-to="/media"]')?.textContent).toContain('metadata_transfer.settings_open_library')

  host.querySelector<HTMLButtonElement>('.metadata-settings__help')!.click()
  expect(showDocumentation).toHaveBeenCalledWith('settings.files.metadata_transfer')
})
