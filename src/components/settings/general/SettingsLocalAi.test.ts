import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createApp, nextTick, type App} from 'vue'
import SettingsLocalAi from './SettingsLocalAi.vue'
import {typedApi} from '@/services/typedApi'
import type {LocalAiStatus} from '@/services/typedApi/localAi'

const {stub, button, toggle, tooltip, dialog, download} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {
    stub: {setup: (_: unknown, {slots}: any) => () => h('div', [slots.title?.(), slots.default?.(), slots.actions?.()])},
    button: {props: ['disabled'], setup: (props: any, {slots}: any) => () => h('button', {disabled: props.disabled}, slots.default?.())},
    toggle: {props: ['modelValue', 'disabled', 'label'], emits: ['update:modelValue'], setup: (props: any, {emit}: any) => () => h('input', {
      type: 'checkbox', checked: props.modelValue, disabled: props.disabled,
      onChange: (event: Event) => emit('update:modelValue', (event.target as HTMLInputElement).checked),
    })},
    tooltip: {setup: (_: unknown, {slots}: any) => () => h('div', {'data-tooltip': ''}, [slots.activator?.({props: {}}), h('div', {'data-tooltip-content': ''}, slots.default?.())])},
    dialog: {props: ['text'], emits: ['confirm', 'close'], setup: (props: any, {emit}: any) => () => h('button', {'data-confirm': '', onClick: () => emit('confirm')}, props.text)},
    download: {setup: (_: unknown, {slots}: any) => () => h('div', {'data-download': ''}, slots.default?.({importing: false}))},
  }
})

vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: button}))
vi.mock('vuetify/lib/components/VSwitch/index.mjs', () => ({VSwitch: toggle}))
vi.mock('vuetify/lib/components/VAlert/index.mjs', () => ({VAlert: stub}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: stub}))
vi.mock('vuetify/lib/components/VProgressLinear/index.mjs', () => ({VProgressLinear: stub}))
vi.mock('vuetify/lib/components/VTooltip/index.mjs', () => ({VTooltip: tooltip}))
vi.mock('@/components/ui/SettingsSection.vue', () => ({default: stub}))
vi.mock('@/components/ui/SettingsCategoryDivider.vue', () => ({default: stub}))
vi.mock('@/components/ui/ButtonDocumentation.vue', () => ({default: stub}))
vi.mock('@/components/ui/ModelDownloadMenu.vue', () => ({default: download}))
vi.mock('@/components/dialogs/DialogConfirm.vue', () => ({default: dialog}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/stores/tasks', () => ({useTasksStore: () => ({})}))
vi.mock('@/stores/dialogs', () => ({useDialogsStore: () => ({localAi: {show: false}})}))
vi.mock('@/services/notificationService', () => ({setNotification: vi.fn()}))
vi.mock('@/services/manualModels', () => ({modelDownloadError: vi.fn()}))
vi.mock('@/services/typedApi', () => ({typedApi: {
  getLocalAiStatus: vi.fn(),
  setLocalAiEnabled: vi.fn(),
  deleteLocalAiModel: vi.fn(),
  streamLocalAiDownload: vi.fn(),
}}))

let app: App | undefined
let host: HTMLDivElement
const flush = async () => { await new Promise(resolve => setTimeout(resolve, 0)); await nextTick() }
const buttons = () => [...host.querySelectorAll('button')]
const findButton = (text: string) => buttons().find(item => item.textContent?.trim() === text || item.getAttribute('aria-label') === text)

async function setup(status: LocalAiStatus) {
  vi.mocked(typedApi.getLocalAiStatus).mockResolvedValue({data: status} as never)
  host = document.createElement('div')
  document.body.append(host)
  app = createApp(SettingsLocalAi)
  app.mount(host)
  await flush()
}

beforeEach(() => { vi.resetAllMocks() })
afterEach(() => { app?.unmount(); app = undefined; host?.remove() })

it('moves explanations into a hint and shows only available model actions', async () => {
  await setup({status: 'disabled', enabled: false, sizeMb: 1066})
  const hint = host.querySelector('[data-tooltip-content]')?.textContent || ''
  for (const key of ['hint', 'enable_hint', 'enable_hint_off', 'how_to_chat', 'how_to_regex', 'how_to_filters', 'how_to_docs']) {
    expect(hint).toContain(`settings_labels.local_ai.${key}`)
  }
  expect(host.querySelector('.local-ai__title .local-ai__beta')?.textContent).toBe('settings_labels.local_ai.beta')
  expect(host.querySelector('[data-download]')).not.toBeNull()
  expect(findButton('settings_labels.local_ai.download')?.disabled).toBe(true)
  expect(findButton('settings_labels.local_ai.open_chat')).toBeUndefined()
  expect(findButton('settings_labels.local_ai.delete_model')).toBeUndefined()
})

it('enables a downloaded model with the main switch and confirms deletion', async () => {
  await setup({status: 'disabled', enabled: false, downloaded: true, path: '/models/ai.gguf'})
  expect(host.textContent).toContain('settings_labels.local_ai.status_disabled_downloaded')
  expect(host.querySelector('[data-download]')).toBeNull()

  vi.mocked(typedApi.setLocalAiEnabled).mockResolvedValue({data: {status: 'downloaded', enabled: true, downloaded: true}} as never)
  host.querySelector<HTMLInputElement>('input')!.click()
  await flush()
  expect(typedApi.setLocalAiEnabled).toHaveBeenCalledWith(true)
  expect(findButton('settings_labels.local_ai.open_chat')).toBeDefined()
  expect(host.querySelector('[data-download]')).toBeNull()

  findButton('settings_labels.local_ai.delete_model')!.click()
  await flush()
  expect(typedApi.deleteLocalAiModel).not.toHaveBeenCalled()
  vi.mocked(typedApi.deleteLocalAiModel).mockResolvedValue({data: {deleted: true, status: {status: 'not_downloaded', enabled: true}}} as never)
  host.querySelector<HTMLButtonElement>('[data-confirm]')!.click()
  await flush()
  expect(typedApi.deleteLocalAiModel).toHaveBeenCalledOnce()
  expect(host.querySelector('[data-download]')).not.toBeNull()
})

it('shows status errors and allows refreshing the status', async () => {
  await setup({status: 'not_downloaded', enabled: true})
  vi.mocked(typedApi.getLocalAiStatus).mockRejectedValueOnce(new Error('Status unavailable'))
  findButton('settings_labels.database.refresh_status')!.click()
  await flush()
  expect(host.textContent).toContain('Status unavailable')

  findButton('settings_labels.database.refresh_status')!.click()
  await flush()
  expect(host.textContent).not.toContain('Status unavailable')
})

it('uses the downloaded flag when a disabled model only reports its cache directory', async () => {
  await setup({status: 'disabled', enabled: false, downloaded: false, path: '/models', sizeMb: 1066})
  expect(host.textContent).toContain('Qwen2.5 1.5B')
  expect(host.textContent).toContain('settings.path_parser.statuses.not_downloaded')
  expect(host.textContent).not.toContain('settings_labels.local_ai.status_disabled_downloaded')
  expect(host.querySelector('[data-download]')).not.toBeNull()
  expect(findButton('settings_labels.local_ai.delete_model')).toBeUndefined()
})
