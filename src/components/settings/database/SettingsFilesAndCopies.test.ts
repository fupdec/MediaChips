import {expect, it, vi} from 'vitest'
import {createApp, h, type VNode} from 'vue'
import SettingsFilesAndCopies from './SettingsFilesAndCopies.vue'

const save = vi.hoisted(() => vi.fn(async () => true))

vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: {render: () => h('button')}}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: {render: () => h('span')}}))
vi.mock('vuetify/lib/components/VAvatar/index.mjs', () => ({VAvatar: {render: () => h('span')}}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/components/settings/SettingsInfoHint.vue', () => ({
  __esModule: true,
  default: {
    props: ['text'],
    setup: (props: {text: string | string[]}) => () => h('span', Array.isArray(props.text) ? props.text.join(' ') : props.text),
  },
}))
vi.mock('@/components/settings/SettingsGroupLabel.vue', () => ({
  __esModule: true,
  default: {props: ['title'], setup: (props: {title: string}) => () => h('div', {'data-group': props.title}, props.title)},
}))
vi.mock('@/components/ui/SettingsSection.vue', () => ({
  __esModule: true,
  default: {setup: (_props: unknown, {slots}: {slots: {default?: () => VNode[]}}) => () => h('div', {'data-settings-card': ''}, slots.default?.())},
}))
vi.mock('@/components/ui/ButtonDocumentation.vue', () => ({__esModule: true, default: {render: () => h('span')}}))
vi.mock('./SettingsFileAvailability.vue', () => ({__esModule: true, default: {render: () => h('section', {id: 'settings-file-availability'})}}))
vi.mock('./SettingsFingerprintSummaryItem.vue', () => ({__esModule: true, default: {render: () => h('div')}}))
vi.mock('@/composable/useSettingsBackfillStream', () => ({FINGERPRINT_BACKFILL: {}, VISUAL_HASH_BACKFILL: {}}))
vi.mock('./SettingsFindMissingMedia.vue', () => ({__esModule: true, default: {render: () => h('section', {id: 'settings-find-missing-media'})}}))
vi.mock('@/components/settings/files/SettingsBulkPathEditing.vue', async () => {
  const {default: SettingsToolPanel} = await import('@/components/settings/SettingsToolPanel.vue')
  return {
    __esModule: true,
    default: {
      props: ['operation'],
      setup: (props: {operation: string}) => () => h(SettingsToolPanel, {
        title: props.operation,
        icon: 'folder-move-outline',
        description: props.operation,
      }, {default: () => h('div')}),
    },
  }
})
vi.mock('@/components/items/MediaCopyDiscovery.vue', () => ({__esModule: true, default: {render: () => h('div')}}))
vi.mock('./SettingsSourceRootMapping.vue', () => ({__esModule: true, default: {render: () => h('div')}}))
vi.mock('@/components/ui/SettingsSwitch.vue', () => ({__esModule: true, default: {render: () => h('div')}}))
vi.mock('./SettingsDuplicateSimilarity.vue', () => ({
  __esModule: true,
  default: {
    setup: (_props: unknown, {expose}: {expose: (value: unknown) => void}) => {
      expose({save})
      return () => [
        h('div', {'data-group': 'duplicateSimilarity.levelsTitle'}, 'duplicateSimilarity.levelsTitle'),
        h('div', {id: 'settings-duplicate-options', 'data-settings-card': ''}),
        h('div', {'data-group': 'duplicateSimilarity.afterMerge'}, 'duplicateSimilarity.afterMerge'),
        h('div', {id: 'settings-duplicate-merge', 'data-settings-card': ''}),
      ]
    },
  },
}))
vi.mock('./SettingsFindDuplicates.vue', () => ({
  __esModule: true,
  default: {
    props: ['saveSimilarity'],
    setup: (props: {saveSimilarity: () => Promise<boolean>}) => () =>
      h('section', {id: 'settings-find-duplicates'}, [h('button', {onClick: () => props.saveSimilarity()})]),
  },
}))

it('groups file tools by purpose and preserves saving duplicate settings', async () => {
  const root = document.createElement('div')
  const app = createApp(SettingsFilesAndCopies)
  app.mount(root)
  try {
    await vi.waitFor(() => {
      expect(root.querySelector('#settings-find-missing-media')).not.toBeNull()
      expect(root.querySelector('#settings-find-duplicates')).not.toBeNull()
    })
    await vi.waitFor(() => expect(root.querySelector('#settings-file-availability')).not.toBeNull())
    const order = [...root.querySelectorAll('[data-group], [id^="settings-"]')]
      .map(element => element.getAttribute('data-group') || element.id)
    expect(order).toEqual([
      'settings-file-availability',
      'settingsLayout.copies_paths_group',
      'settings-find-missing-media',
      'settings-change-root',
      'settings-bulk-paths',
      'settings-detach-copies',
      'settingsLayout.copies_duplicates_group',
      'settings-copy-discovery',
      'settings-source-mapping',
      'settings-find-duplicates',
      'duplicateSimilarity.levelsTitle',
      'settings-duplicate-options',
      'duplicateSimilarity.afterMerge',
      'settings-duplicate-merge',
      'duplicateSimilarity.reliabilityTitle',
      'settings-duplicate-verification',
      'settings-duplicate-automation',
      'settings-file-fingerprints',
    ])
    for (const [id, key] of [
      ['settings-change-root', 'root'],
      ['settings-bulk-paths', 'text'],
      ['settings-detach-copies', 'detach'],
      ['settings-copy-discovery', 'settingsLayout.copies_discovery_description'],
      ['settings-source-mapping', 'settingsLayout.copies_mapping_description'],
    ]) {
      expect(root.querySelector(`#${id}`)?.textContent).toContain(key)
    }
    expect(root.querySelector('details, summary')).toBeNull()
    for (const id of [
      'settings-change-root',
      'settings-bulk-paths',
      'settings-detach-copies',
      'settings-copy-discovery',
      'settings-source-mapping',
      'settings-duplicate-verification',
      'settings-duplicate-automation',
      'settings-file-fingerprints',
    ]) {
      const section = root.querySelector(`#${id}`)!
      const header = section.querySelector('.settings-tool-panel__header')!
      expect(header.firstElementChild?.classList.contains('settings-tool-panel__icon')).toBe(true)
      expect(section.querySelector('.settings-tool-panel__content')).not.toBeNull()
    }
    const pathCards = ['settings-find-missing-media', 'settings-change-root', 'settings-bulk-paths', 'settings-detach-copies']
      .map(id => root.querySelector(`#${id}`)?.closest('[data-settings-card]'))
    expect(pathCards.every(Boolean)).toBe(true)
    expect(new Set(pathCards).size).toBe(4)
    const copyCards = ['settings-copy-discovery', 'settings-source-mapping', 'settings-find-duplicates', 'settings-duplicate-options', 'settings-duplicate-merge', 'settings-duplicate-verification', 'settings-duplicate-automation', 'settings-file-fingerprints']
      .map(id => root.querySelector(`#${id}`)?.closest('[data-settings-card]'))
    expect(copyCards.every(Boolean)).toBe(true)
    expect(new Set(copyCards).size).toBe(8)
    root.querySelector<HTMLButtonElement>('#settings-find-duplicates button')!.click()
    expect(save).toHaveBeenCalledTimes(1)
  } finally {
    app.unmount()
  }
})
