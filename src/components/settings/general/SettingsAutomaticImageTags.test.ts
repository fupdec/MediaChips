import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createApp, nextTick, type App} from 'vue'
import SettingsAutomaticImageTags from './SettingsAutomaticImageTags.vue'
import {typedApi} from '@/services/typedApi'

const {stub, select, toggle} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {
    stub: {setup: (_: unknown, {slots}: any) => () => h('div', slots.default?.())},
    select: {props: ['modelValue', 'disabled', 'items'], emits: ['update:modelValue'], setup: (props: any, {emit}: any) => () => h('select', {
      multiple: true, disabled: props.disabled, onChange: (event: Event) => emit('update:modelValue', [...(event.target as HTMLSelectElement).selectedOptions].map(option => Number(option.value))),
    }, props.items.map((item: any) => h('option', {value: item.id, selected: props.modelValue.includes(item.id)}, item.pickerTitle)))},
    toggle: {props: ['modelValue', 'disabled'], emits: ['update:modelValue'], setup: (props: any, {emit}: any) => () => h('input', {
      type: 'checkbox', checked: props.modelValue, disabled: props.disabled, onChange: (event: Event) => emit('update:modelValue', (event.target as HTMLInputElement).checked),
    })},
  }
})
vi.mock('vuetify/lib/components/VAutocomplete/index.mjs', () => ({VAutocomplete: select}))
vi.mock('vuetify/lib/components/VSwitch/index.mjs', () => ({VSwitch: toggle}))
vi.mock('vuetify/lib/components/VAlert/index.mjs', () => ({VAlert: stub}))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: stub}))
vi.mock('@/components/ui/SettingsSection.vue', () => ({default: stub}))
vi.mock('@/components/ui/SettingsCategoryDivider.vue', () => ({default: stub}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({meta: [
  {id: 5, name: 'Content', type: 'array', categoryKind: 'generic'},
  {id: 6, name: 'People', type: 'array', categoryKind: 'person'},
]})}))
vi.mock('@/services/typedApi', () => ({typedApi: {getSettings: vi.fn(), getClipModelStatus: vi.fn(), putSetting: vi.fn()}}))
let app: App, host: HTMLDivElement
const flush = async () => { await new Promise(resolve => setTimeout(resolve, 0)); await nextTick() }
const setup = async () => {
  host = document.createElement('div')
  document.body.append(host)
  app = createApp(SettingsAutomaticImageTags)
  app.mount(host)
  await flush()
}
beforeEach(() => {
  vi.resetAllMocks()
  vi.mocked(typedApi.getSettings).mockResolvedValue({data: []} as never)
  vi.mocked(typedApi.getClipModelStatus).mockResolvedValue({data: {status: 'downloaded'}} as never)
  vi.mocked(typedApi.putSetting).mockResolvedValue({data: [1]} as never)
})
afterEach(() => { app?.unmount(); host?.remove() })
it('requires category selection before enabling and saves the chosen categories', async () => {
  await setup()
  const checkbox = host.querySelector('input')!
  expect(checkbox.disabled).toBe(true)
  const category = host.querySelector('select')!
  expect([...category.options].map(option => option.value)).toEqual(['5'])
  category.options[0].selected = true
  category.dispatchEvent(new Event('change'))
  await flush()
  expect(typedApi.putSetting).toHaveBeenLastCalledWith('automaticImageTags', '{"enabled":false,"metaIds":[5]}')
  expect(checkbox.disabled).toBe(false)
  checkbox.click()
  await flush()
  expect(typedApi.putSetting).toHaveBeenLastCalledWith('automaticImageTags', '{"enabled":true,"metaIds":[5]}')
  expect(host.textContent).toContain('automatic_image_tags.running')
})
it('restores the saved configuration and keeps it when saving fails', async () => {
  vi.mocked(typedApi.getSettings).mockResolvedValue({data: [{option: 'automaticImageTags', value: '{"enabled":true,"metaIds":[5,6]}'}]} as never)
  vi.mocked(typedApi.putSetting).mockRejectedValueOnce(new Error('Cannot save'))
  await setup()
  const checkbox = host.querySelector('input')!
  expect(checkbox.checked).toBe(true)
  checkbox.click()
  await flush()
  expect(host.textContent).toContain('Cannot save')
  expect(checkbox.checked).toBe(true)
})
it('explains the one-time setup when the visual model is missing', async () => {
  vi.mocked(typedApi.getClipModelStatus).mockResolvedValue({data: {status: 'not_downloaded'}} as never)
  await setup()
  expect(host.textContent).toContain('automatic_image_tags.model_hint')
})
