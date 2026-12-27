import {expect, it, vi} from 'vitest'
import {createApp, defineComponent, h, type PropType} from 'vue'
import SettingsBulkPathEditing from './SettingsBulkPathEditing.vue'

vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({
  VBtn: defineComponent({setup: (_props, {slots}) => () => h('button', slots.default?.())}),
}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: {render: () => h('span')}}))
vi.mock('vuetify/lib/components/VCard/index.mjs', () => {
  const stub = {setup: (_props: unknown, {slots}: {slots: {default?: () => unknown}}) => () => h('div', slots.default?.() as never)}
  return {VCard: stub, VCardText: stub}
})
vi.mock('vuetify/lib/components/VTextField/index.mjs', () => {
  const stub = {setup: (_props: unknown, {slots}: {slots: {default?: () => unknown}}) => () => h('div', slots.default?.() as never)}
  return {VTextField: stub}
})
vi.mock('vuetify/lib/components/VChip/index.mjs', () => {
  const stub = {setup: (_props: unknown, {slots}: {slots: {default?: () => unknown}}) => () => h('div', slots.default?.() as never)}
  return {VChip: stub}
})
vi.mock('vuetify/lib/components/VVirtualScroll/index.mjs', () => {
  const stub = {setup: (_props: unknown, {slots}: {slots: {default?: () => unknown}}) => () => h('div', slots.default?.() as never)}
  return {VVirtualScroll: stub}
})
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('vuetify', () => ({useDisplay: () => ({xs: false, xl: false})}))
vi.mock('@/stores/items', () => ({useItemsStore: () => ({updateItem: vi.fn()})}))
vi.mock('@/stores/dialogs', () => ({useDialogsStore: () => ({process: {show: false}})}))
vi.mock('@/stores/notifications', () => ({useNotificationsStore: () => ({setNotification: vi.fn()})}))
vi.mock('@/services/typedApi', () => ({typedApi: {}}))
vi.mock('@/components/settings/SettingsInfoHint.vue', () => ({__esModule: true, default: {render: () => h('span')}}))
vi.mock('@/components/ui/ButtonDocumentation.vue', () => ({__esModule: true, default: {render: () => h('span')}}))
vi.mock('@/components/elements/DialogHeader.vue', () => ({__esModule: true, default: {render: () => h('span')}}))
vi.mock('@/components/dialogs/DialogBrowseFolder.vue', () => ({__esModule: true, default: {render: () => h('span')}}))
vi.mock('@/components/dialogs/DialogRelinkMedia.vue', () => ({
  __esModule: true,
  default: defineComponent({
    props: {modelValue: Boolean},
    setup: (props, {slots}) => () => props.modelValue
      ? h('div', {'data-dialog': slots.editor ? 'text' : 'root'}, [slots.modes?.({busy: false})])
      : null,
  }),
}))
vi.mock('@/components/dialogs/DialogDetachCopies.vue', () => ({
  __esModule: true,
  default: defineComponent({
    props: {modelValue: Boolean as PropType<boolean>},
    setup: props => () => props.modelValue ? h('div', {'data-dialog': 'detach'}) : null,
  }),
}))

it.each([
  ['root', 'media.relink.change_root'],
  ['text', 'settings_labels.tools.bulk_edit_paths_btn'],
  ['detach', 'media.detach_copies.title'],
] as const)('opens only the %s tool from its own section', async (operation, title) => {
  const root = document.createElement('div')
  const app = createApp({render: () => h(SettingsBulkPathEditing, {operation})})
  const stub = defineComponent({setup: (_props, {slots}) => () => h('div', slots.default?.())})
  for (const name of ['v-icon', 'v-card-text', 'v-text-field', 'v-chip', 'v-virtual-scroll']) app.component(name, stub)
  app.component('v-btn', defineComponent({setup: (_props, {slots}) => () => h('button', slots.default?.())}))
  app.mount(root)
  try {
    expect(root.querySelector('h3')?.textContent).toBe(title)
    expect(root.querySelector('[data-dialog]')).toBeNull()
    root.querySelector<HTMLButtonElement>('.settings-tool-panel__header button')!.click()
    await vi.waitFor(() => expect(root.querySelector('[data-dialog]')?.getAttribute('data-dialog')).toBe(operation))
    expect(root.querySelectorAll('[data-dialog]')).toHaveLength(1)
  } finally {
    app.unmount()
  }
})
