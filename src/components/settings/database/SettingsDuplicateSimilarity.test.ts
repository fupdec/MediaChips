import {expect, it, vi} from 'vitest'
import {createApp, h, type VNode} from 'vue'
import {defaultDuplicatePolicy} from '@shared/duplicateSimilarity'
import SettingsDuplicateSimilarity from './SettingsDuplicateSimilarity.vue'

vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: {render: () => h('button')}}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: {render: () => h('span')}}))
vi.mock('vuetify/lib/components/VSwitch/index.mjs', () => ({VSwitch: {render: () => h('div')}}))
vi.mock('vuetify/lib/components/VSelect/index.mjs', () => ({
  VSelect: {
    props: ['items'],
    setup: (props: {items?: Array<{value: string; props?: {prependIcon?: string}}>}) => () =>
      h('div', props.items?.map(item => h('span', {'data-option': item.value, 'data-icon': item.props?.prependIcon}))),
  },
}))
vi.mock('vuetify/lib/components/VBtnToggle/index.mjs', () => ({VBtnToggle: {render: () => h('div')}}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key, locale: {value: 'en'}})}))
vi.mock('vue-router', () => ({useRouter: () => ({push: vi.fn()})}))
vi.mock('@/stores/settings', () => ({
  useSettingsStore: () => ({duplicateSimilarityPolicy: JSON.stringify(defaultDuplicatePolicy)}),
}))
vi.mock('@/services/settingsService', () => ({setOption: vi.fn()}))
vi.mock('@/composable/useProFeatureGate', () => ({useProFeatureGate: () => ({requirePro: () => true})}))
vi.mock('@/components/settings/SettingsGroupLabel.vue', () => ({
  __esModule: true,
  default: {props: ['title'], setup: (props: {title: string}) => () => h('div', {'data-group': props.title}, props.title)},
}))
vi.mock('@/components/ui/SettingsSection.vue', () => ({
  __esModule: true,
  default: {
    props: ['id'],
    setup: (props: {id: string}, {slots}: {slots: {default?: () => VNode[]}}) => () =>
      h('div', {id: props.id, 'data-settings-card': ''}, slots.default?.()),
  },
}))

it('places recognition and merging under separate page-level headings and cards', () => {
  const root = document.createElement('div')
  const target = document.createElement('div')
  target.id = 'duplicates-search-option'
  document.body.append(target, root)
  const app = createApp(SettingsDuplicateSimilarity)
  app.config.warnHandler = () => {}
  app.component('I18nT', {render: () => h('div')})
  app.mount(root)
  try {
    const wrapper = root.querySelector('.similarity-settings')!
    expect([...wrapper.children].map(element => element.getAttribute('data-group') || element.id)).toEqual([
      'duplicateSimilarity.levelsTitle',
      'settings-duplicate-options',
      'duplicateSimilarity.afterMerge',
      'settings-duplicate-merge',
    ])
    expect(root.querySelector('#settings-duplicate-options .level-list')).not.toBeNull()
    const rows = [...root.querySelectorAll('#settings-duplicate-options .level-row')]
    expect(rows.length).toBeGreaterThan(0)
    for (const row of rows) {
      expect(row.tagName).toBe('LI')
      expect(row.querySelector('.settings-responsive-row__icon')).not.toBeNull()
      expect(row.querySelector('.settings-responsive-row__actions .level-row__action')).not.toBeNull()
    }
    const comparison = root.querySelector('.similarity-strictness [role="radiogroup"]')
    if (defaultDuplicatePolicy().searchSimilarVideos) {
      expect(comparison).not.toBeNull()
      expect(comparison?.querySelectorAll('[role="radio"]')).toHaveLength(3)
    }
    expect(root.querySelector('#settings-duplicate-merge .similarity-auto .settings-responsive-row__icon')).not.toBeNull()
    expect(root.querySelector('#settings-duplicate-merge .similarity-outcome')).not.toBeNull()
    expect([...root.querySelectorAll('#settings-duplicate-merge [prepend-inner-icon]')]
      .map(select => select.getAttribute('prepend-inner-icon'))).toEqual(['mdi-high-definition', 'mdi-content-save-all'])
    expect(Object.fromEntries([...root.querySelectorAll('#settings-duplicate-merge [data-option]')]
      .map(option => [option.getAttribute('data-option'), option.getAttribute('data-icon')]))).toEqual({
      quality: 'mdi-high-definition',
      largest: 'mdi-file-upload-outline',
      smallest: 'mdi-file-download-outline',
      oldest: 'mdi-history',
      newest: 'mdi-new-box',
      keep: 'mdi-content-save-all',
      delete: 'mdi-delete-outline',
    })
    expect(root.querySelector('[data-settings-card] [data-settings-card]')).toBeNull()
  } finally {
    app.unmount()
    root.remove()
    target.remove()
  }
})
