import {expect, it, vi} from 'vitest'
import {createApp, h, nextTick, reactive} from 'vue'
import SettingsFindDuplicates from './SettingsFindDuplicates.vue'

const state = vi.hoisted(() => ({selects: {} as Record<string, (value: number) => void>}))

vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: {render: () => h('button')}}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: {render: () => h('span')}}))
vi.mock('vuetify/lib/components/VSelect/index.mjs', () => ({
  VSelect: {
    props: ['items', 'label'],
    emits: ['update:modelValue'],
    setup: (props: {items?: Array<{value: string | number; props?: {prependIcon?: string}}>; label: string}, {emit}: {emit: (event: 'update:modelValue', value: number) => void}) => {
      state.selects[props.label] = value => emit('update:modelValue', value)
      return () => h('div', {'data-select': props.label}, props.items?.map(item =>
        h('span', {'data-option': String(item.value), 'data-icon': item.props?.prependIcon})))
    },
  },
}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/services/apiClient', () => ({apiClient: {get: vi.fn(async () => ({data: []}))}}))
vi.mock('@/stores/app', () => {
  const app = reactive({mediaTypes: [
    {id: 1, type: 'video', name: 'Videos', icon: 'video'},
    {id: 2, type: 'image', name: 'Images', icon: 'mdi-image'},
    {id: 3, type: 'audio', name: 'Audio'},
    {id: 4, type: 'custom', name: 'Custom'},
  ]})
  return {useAppStore: () => app}
})
vi.mock('@/stores/plugins', () => ({usePluginsStore: () => ({isAdultEnabled: true})}))
vi.mock('@/stores/dialogs', () => ({useDialogsStore: () => ({})}))
vi.mock('@/components/ui/ButtonDocumentation.vue', () => ({default: {render: () => h('span')}}))
vi.mock('@/components/settings/SettingsToolPanel.vue', () => ({
  default: {setup: (_: unknown, {slots}: {slots: {default?: () => unknown}}) => () => h('div', slots.default?.() as never)},
}))

it('shows configured media icons and matching mode icons for each media type', async () => {
  const root = document.createElement('div')
  const app = createApp(SettingsFindDuplicates)
  app.mount(root)
  const options = (label: string) => Object.fromEntries(
    [...root.querySelectorAll(`[data-select="settings_labels.database.${label}"] [data-option]`)]
      .map(option => [option.getAttribute('data-option'), option.getAttribute('data-icon')]),
  )
  try {
    const selectedIcons = () => [...root.querySelectorAll('[data-select]')]
      .map(select => select.getAttribute('prepend-inner-icon'))
    expect(selectedIcons()).toEqual(['mdi-video', 'mdi-file-compare'])
    expect(options('find_duplicates_media_type')).toEqual({
      1: 'mdi-video',
      2: 'mdi-image',
      3: 'mdi-music',
      4: 'mdi-file-outline',
    })
    expect(options('find_duplicates_mode')).toEqual({
      similarity: 'mdi-file-compare',
      fingerprint: 'mdi-fingerprint',
      visualHash: 'mdi-view-grid-outline',
      scene: 'mdi-movie-search-outline',
      filesize: 'mdi-harddisk',
      path: 'mdi-folder',
    })
    state.selects['settings_labels.database.find_duplicates_media_type'](2)
    await nextTick()
    expect(selectedIcons()).toEqual(['mdi-image', 'mdi-file-compare'])
    expect(options('find_duplicates_mode')).toEqual({
      similarity: 'mdi-file-compare',
      path: 'mdi-folder',
      filesize: 'mdi-harddisk',
    })
  } finally {
    app.unmount()
  }
})