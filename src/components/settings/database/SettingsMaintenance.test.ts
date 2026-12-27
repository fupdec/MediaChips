import {expect, it, vi} from 'vitest'
import {createApp, h, type VNode} from 'vue'
import SettingsMaintenance from './SettingsMaintenance.vue'

const {stub, card} = vi.hoisted(() => {
  return {
    stub: (id: string) => ({
      __esModule: true,
      default: {render: () => h('section', {id})},
    }),
    card: (content: VNode[]) => h('div', {'data-settings-card': ''}, content),
  }
})

vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/components/ui/SettingsSection.vue', () => ({
  __esModule: true,
  default: {setup: (_props: unknown, {slots}: {slots: {default?: () => VNode[]}}) => () => card(slots.default?.() || [])},
}))
vi.mock('@/components/ui/SettingsSwitch.vue', () => ({
  __esModule: true,
  default: {render: () => h('div', {id: 'remote-switch'})},
}))
vi.mock('@/components/settings/SettingsGroupLabel.vue', () => ({
  __esModule: true,
  default: {props: ['title'], setup: (props: {title: string}) => () => h('div', {'data-group': props.title})},
}))
vi.mock('@/composable/useSettingsBackfillStream', () => ({
  CLIP_EMBEDDING_BACKFILL: {elementId: 'clip'},
  FINGERPRINT_BACKFILL: {elementId: 'fingerprint'},
  MEDIA_CREATED_BACKFILL: {elementId: 'created'},
  VIDEO_CODEC_BACKFILL: {elementId: 'codec'},
  VISUAL_HASH_BACKFILL: {elementId: 'visual'},
}))
vi.mock('./SettingsBackfillTask.vue', () => ({
  __esModule: true,
  default: {
    props: ['config'],
    setup: (props: {config: {elementId: string}}, {slots}: {slots: {default?: () => VNode[]}}) =>
      () => h('section', {id: props.config.elementId}, slots.default?.()),
  },
}))
vi.mock('./SettingsLibraryHealthGuide.vue', () => stub('guide'))
vi.mock('./SettingsDetectFaces.vue', () => stub('faces'))
vi.mock('./SettingsClearGeneratedImages.vue', () => stub('clear'))
vi.mock('./SettingsLibraryReset.vue', () => stub('reset'))
vi.mock('./SettingsGenerateVideoImages.vue', () => ({
  __esModule: true,
  default: {render: () => [card([h('section', {id: 'preview'})]), card([h('section', {id: 'grid'})])]},
}))
vi.mock('./SettingsTagImageAiUpscale.vue', () => ({
  __esModule: true,
  default: {render: () => card([h('section', {id: 'upscale'})])},
}))

it('shows each maintenance tool in a separate card under its group', async () => {
  const root = document.createElement('div')
  const app = createApp(SettingsMaintenance)
  app.mount(root)
  try {
    await vi.waitFor(() => expect(root.querySelectorAll('section')).toHaveLength(12))
    const order = [...root.querySelectorAll('[data-group], section')]
      .map(element => element.getAttribute('data-group') || element.id)
    expect(order).toEqual([
      'guide',
      'settingsLayout.maintenance_data_analysis',
      'codec', 'created', 'fingerprint', 'visual', 'clip', 'faces',
      'settingsLayout.maintenance_images',
      'preview', 'grid', 'upscale',
      'settingsLayout.maintenance_cleanup',
      'clear', 'reset',
    ])
    const cards = [...root.querySelectorAll('[data-settings-card]')]
    expect(cards).toHaveLength(11)
    for (const element of cards) expect(element.querySelectorAll(':scope > section')).toHaveLength(1)
    expect(root.querySelector('#settings-duplicate-index #fingerprint')).not.toBeNull()
    expect(root.querySelector('#fingerprint #remote-switch')).not.toBeNull()
  } finally {
    app.unmount()
  }
})
