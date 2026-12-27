import {afterEach, expect, it, vi} from 'vitest'
import {createApp, nextTick, type App} from 'vue'
import SettingsSourceRootMapping from './SettingsSourceRootMapping.vue'

const {stub, field, select, button, chip, api} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {
    stub: {setup: (_: unknown, {slots}: any) => () => h('div', slots.default?.())},
    field: {
      props: ['modelValue', 'label'],
      emits: ['update:modelValue'],
      setup: (props: any, {emit}: any) => () => h('input', {
        'data-label': props.label, value: props.modelValue,
        onInput: (event: Event) => emit('update:modelValue', (event.target as HTMLInputElement).value),
      }),
    },
    select: {
      props: ['modelValue', 'items', 'label'],
      emits: ['update:modelValue'],
      setup: (props: any, {emit}: any) => () => h('select', {
        'data-label': props.label, value: props.modelValue ?? '',
        onChange: (event: Event) => emit('update:modelValue', (event.target as HTMLSelectElement).value || null),
      }, (props.items || []).map((item: any) => h('option', {value: item.value ?? ''}, item.title))),
    },
    button: {
      props: ['disabled'],
      setup: (props: any, {slots, attrs}: any) => () => h('button', {disabled: props.disabled, ...attrs}, slots.default?.()),
    },
    chip: {
      setup: (_: unknown, {slots, attrs}: any) => () => h('button', attrs, slots.default?.()),
    },
    api: {get: vi.fn(), post: vi.fn()},
  }
})

vi.mock('vuetify/lib/components/VTextField/index.mjs', () => ({VTextField: field}))
vi.mock('vuetify/lib/components/VSelect/index.mjs', () => ({VSelect: select}))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: button}))
vi.mock('vuetify/lib/components/VChip/index.mjs', () => ({VChip: chip}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: stub}))
vi.mock('vuetify/lib/components/VAlert/index.mjs', () => ({VAlert: stub}))
vi.mock('vuetify/lib/components/VSwitch/index.mjs', () => ({VSwitch: stub}))
vi.mock('vuetify/lib/components/VList/index.mjs', () => ({VListItem: stub}))
vi.mock('@/components/dialogs/DialogBrowseFolder.vue', () => ({default: stub}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string, values?: Record<string, unknown>) => values ? `${key}:${JSON.stringify(values)}` : key})}))
vi.mock('@/services/apiClient', () => ({apiClient: api}))
vi.mock('@/services/cloudFolderBrowse', () => ({listCloudFolders: vi.fn()}))
vi.mock('@/services/nasBrowse', () => ({listNasDirectory: vi.fn(), nasBrowserPath: vi.fn(), nasRelativePath: vi.fn()}))

let app: App, host: HTMLDivElement
const flush = async () => { await new Promise(resolve => setTimeout(resolve, 0)); await nextTick() }
const mount = async () => {
  host = document.createElement('div')
  document.body.append(host)
  app = createApp(SettingsSourceRootMapping)
  app.mount(host)
  await flush()
}

afterEach(() => { app?.unmount(); host?.remove(); vi.resetAllMocks() })

it('fills the local folder from a mounted volume and previews matches', async () => {
  api.get.mockImplementation(async (url: string) => {
    if (url === '/api/source-mapping') return {data: {sources: []}}
    if (url === '/api/source-mapping/matches') return {data: {suggestions: []}}
    if (url === '/api/nas/connections') return {data: [{id: 'nas-1', name: 'Media', protocol: 'webdav', root: '/'}]}
    if (url === '/api/cloud-accounts') return {data: []}
    if (url === '/api/source-mapping/suggestions') return {data: {volumes: [{rootKey: '/Volumes/Media', label: 'Media'}]}}
    throw new Error(url)
  })
  api.post.mockResolvedValue({data: {linked: 3, alreadyLinked: 1, missing: 0, sizeMismatch: 0, occupied: 0, sampleMismatch: 0, items: [], truncated: false}})
  await mount()
  expect(host.textContent).toContain('sourceMapping.local_side')
  const volume = [...host.querySelectorAll('button')].find(button => button.textContent?.includes('Media'))
  volume?.click()
  await flush()
  const local = host.querySelector<HTMLInputElement>('[data-label="sourceMapping.local_root"]')
  expect(local?.value).toBe('/Volumes/Media')
  const preview = [...host.querySelectorAll('button')].find(button => button.textContent?.includes('sourceMapping.preview'))
  preview?.click()
  await flush()
  expect(api.post).toHaveBeenCalledWith('/api/source-mapping/preview', expect.objectContaining({
    left: {kind: 'local', rootKey: '/Volumes/Media'},
    right: expect.objectContaining({connectionId: 'nas-1'}),
  }))
  expect(host.querySelector('[data-testid="source-root-mapping-report"]')?.textContent).toContain('3')
})
