import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createApp, nextTick, type App} from 'vue'

const api = vi.hoisted(() => ({jobs: vi.fn(), sources: vi.fn(), destinations: vi.fn(), create: vi.fn()}))
const get = vi.hoisted(() => vi.fn())
const vuetify = vi.hoisted(() => async (...names: string[]) => {
  const {defineComponent, h} = await vi.importActual<typeof import('vue')>('vue')
  const slot = defineComponent({setup: (_props, {slots}) => () => h('div', slots.default?.())})
  const field = defineComponent({
    props: ['modelValue'], emits: ['update:modelValue'],
    setup(props, {slots, emit, expose}) {
      expose({focus() {}})
      return () => h('div', [
        h('input', {value: props.modelValue, onInput: (event: Event) => emit('update:modelValue', (event.target as HTMLInputElement).value)}),
        slots['append-inner']?.(),
      ])
    },
  })
  const button = defineComponent({
    props: ['icon', 'disabled'],
    setup: (props, {slots}) => () => h('button', {'data-icon': props.icon, disabled: props.disabled}, slots.default?.()),
  })
  const known: Record<string, unknown> = {VDialog: slot, VCard: slot, VCardText: slot, VTextField: field, VBtn: button}
  return Object.fromEntries(names.map(name => [name, known[name] || {render: () => null}]))
})
vi.mock('vuetify/lib/components/VAlert/index.mjs', () => vuetify('VAlert'))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => vuetify('VBtn'))
vi.mock('vuetify/lib/components/VCard/index.mjs', () => vuetify('VCard', 'VCardText'))
vi.mock('vuetify/lib/components/VCheckbox/index.mjs', () => vuetify('VCheckbox'))
vi.mock('vuetify/lib/components/VChip/index.mjs', () => vuetify('VChip'))
vi.mock('vuetify/lib/components/VDialog/index.mjs', () => vuetify('VDialog'))
vi.mock('vuetify/lib/components/VFileInput/index.mjs', () => vuetify('VFileInput'))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => vuetify('VIcon'))
vi.mock('vuetify/lib/components/VProgressLinear/index.mjs', () => vuetify('VProgressLinear'))
vi.mock('vuetify/lib/components/VSelect/index.mjs', () => vuetify('VSelect'))
vi.mock('vuetify/lib/components/VTextField/index.mjs', () => vuetify('VTextField'))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key, te: () => true, locale: {value: 'en'}})}))
vi.mock('@/services/apiClient', () => ({apiClient: {get}}))
vi.mock('@/services/typedApi/originalOperations', () => ({originalOperationsApi: api}))
vi.mock('@/services/typedApi/mediaCopies', () => ({downloadMediaCopy: vi.fn()}))
const device = vi.hoisted(() => ({deviceDownloadJobs: vi.fn((_ids: readonly number[]): unknown[] => []), cancelDeviceDownload: vi.fn(), forgetDeviceDownload: vi.fn()}))
vi.mock('@/services/deviceDownloads', () => device)
vi.mock('@/stores/app', () => ({useAppStore: () => ({dbPath: 'db', localhost: ''})}))
vi.mock('@/stores/items', () => ({useItemsStore: () => ({updateItem: vi.fn()})}))
vi.mock('@/stores/dialogs', () => ({useDialogsStore: () => ({mediaEditing: {}})}))
vi.mock('@/composable/itemsListSync', () => ({useItemsListSync: () => ({getItemsFromDb: vi.fn()})}))
const browser = vi.hoisted(() => ({props: {} as Record<string, unknown>, confirm: (_paths: string[]) => {}}))
vi.mock('./DialogBrowseFolder.vue', () => ({default: {
  props: ['initialPath', 'directoryLoader'], emits: ['confirm'],
  setup(props: Record<string, unknown>, {emit}: {emit: (event: string, value: string[]) => void}) {
    browser.props = props
    browser.confirm = paths => emit('confirm', paths)
    return () => null
  },
}}))
vi.mock('./OriginalCopyPicker.vue', () => ({default: {render: () => null}}))
vi.mock('@/components/elements/DialogHeader.vue', () => ({default: {render: () => null}}))
vi.mock('@/components/elements/CompactPath.vue', () => ({default: {render: () => null}}))

import DialogOriginalOperations from './DialogOriginalOperations.vue'
import {downloadMediaCopy} from '@/services/typedApi/mediaCopies'

const connectionId = '11111111-1111-4111-8111-111111111111'
const settle = async () => { for (let i = 0; i < 10; i++) { await Promise.resolve(); await nextTick() } }

let app: App | undefined
let root: HTMLElement
async function open(kind: string, props: Record<string, unknown> = {}) {
  root = document.createElement('div')
  app = createApp(DialogOriginalOperations, {modelValue: true, mediaIds: [1], ...props})
  app.mount(root)
  await settle()
  const action = [...root.querySelectorAll('button')].find(item => item.textContent?.trim() === `originals.${kind}`)!
  action.click()
  await settle()
}
async function pick(path: string) {
  root.querySelector<HTMLButtonElement>('[data-icon="mdi-folder-search-outline"]')!.click()
  await settle()
  const {initialPath} = browser.props
  browser.confirm([path])
  await settle()
  return initialPath
}
const input = () => root.querySelector('input')!
const submitDisabled = () => root.querySelector<HTMLButtonElement>('button[type="submit"]')!.disabled

describe('choosing a destination folder for original operations', () => {
  beforeEach(() => {
    api.jobs.mockResolvedValue({data: []})
    api.sources.mockResolvedValue({data: {items: [{mediaId: 1, copies: [], info: {provider: 'nas', path: 'nas://x', name: 'a.mp4', writable: true,
      source: {connectionId, key: 'films/a.mp4'}}}]}})
    get.mockResolvedValue({data: [{id: connectionId, name: 'NAS', root: '/share'}]})
  })

  afterEach(() => { app?.unmount(); app = undefined })

  it('downloads into a folder of the server, whatever the source is', async () => {
    await open('download')
    await pick('/home/user/Videos')
    expect(input().value).toBe('/home/user/Videos')
    expect(browser.props.directoryLoader).toBeUndefined()
    expect(submitDisabled()).toBe(false)
  })

  it('moves inside the NAS, starting next to the file, and accepts the root only when it was picked', async () => {
    await open('move')
    expect(submitDisabled()).toBe(true)
    expect(await pick('/share')).toBe('/share/films')
    expect(input().value).toBe('')
    expect(submitDisabled()).toBe(false)
  })

  it('waits for a name after the parent of a new folder was picked', async () => {
    await open('mkdir')
    await pick('/share/films')
    expect(input().value).toBe('films/')
    expect(submitDisabled()).toBe(true)
    input().value = 'films/new'
    input().dispatchEvent(new Event('input'))
    await settle()
    expect(submitDisabled()).toBe(false)
  })

  it('explains a path outside of the source instead of using it', async () => {
    await open('move')
    await pick('/other')
    expect(input().value).toBe('')
    expect(submitDisabled()).toBe(true)
  })
})

describe('operations history', () => {
  const KINDS = ['download', 'transfer', 'rename', 'move', 'delete', 'mkdir', 'upload']
  const job = (kind: string, id: string, createdAt: string, state = 'completed') => ({id, createdAt, state, items: [{id, kind, state, bytes: 0, total: 0,
    ...(['mkdir', 'upload'].includes(kind) ? {} : {mediaId: 1}), target: {connectionId, key: `films/${id}`}}]})

  beforeEach(() => {
    api.jobs.mockResolvedValue({data: KINDS.map((kind, index) => job(kind, kind, `2026-01-0${index + 1}T00:00:00.000Z`))})
    api.sources.mockResolvedValue({data: {items: [{mediaId: 1, copies: [], info: {provider: 'nas', path: 'nas://x', name: 'a.mp4', writable: true,
      source: {connectionId, key: 'films/a.mp4'}}}]}})
  })
  afterEach(() => { app?.unmount(); app = undefined; device.deviceDownloadJobs.mockReturnValue([]) })

  const names = () => [...root.querySelectorAll('.originals-job__name')].map(item => item.textContent)
  const button = (text: string) => [...root.querySelectorAll<HTMLButtonElement>('.originals-job button')].find(item => item.textContent === text)!

  it('lists every kind of server operation and downloads to this device, newest first', async () => {
    const saved = job('download', 'device', '2026-01-05T12:00:00.000Z', 'running')
    device.deviceDownloadJobs.mockReturnValue([saved])
    await open('download')
    expect(device.deviceDownloadJobs).toHaveBeenCalledWith([1])
    expect(names()).toEqual(['originals.upload', 'originals.mkdir', 'originals.download_device', 'originals.delete', 'originals.move',
      'originals.rename', 'originals.transfer', 'originals.download'])
    button('common.cancel').click()
    await settle()
    expect(device.cancelDeviceDownload).toHaveBeenCalledWith('device')
  })

  it('repeats a failed download to this device and replaces its entry once it has started', async () => {
    const failed = job('download', 'device', '2026-01-05T12:00:00.000Z', 'failed')
    Object.assign(failed.items[0], {copyId: 'copy'})
    device.deviceDownloadJobs.mockReturnValue([failed])
    vi.mocked(downloadMediaCopy).mockResolvedValueOnce(false).mockResolvedValueOnce(true)
    await open('download')
    button('originals.retry').click()
    await settle()
    expect(downloadMediaCopy).toHaveBeenCalledWith(1, 'copy')
    expect(device.forgetDeviceDownload).not.toHaveBeenCalled()
    button('originals.retry').click()
    await settle()
    expect(device.forgetDeviceDownload).toHaveBeenCalledWith('device')
  })
})

describe('choosing a file of a card', () => {
  const copy = (id: string, primary: boolean) => ({id, path: `/v/${id}.mp4`, provider: 'local', availability: 'available', primary})
  const info = (id: string, copyId?: string) => ({provider: 'local', path: `/v/${id}.mp4`, name: `${id}.mp4`, writable: true, source: {key: `/v/${id}.mp4`}, copyId})
  const lookup = (row: object) => ({data: {items: [{mediaId: 1, ...row}]}})
  const state = () => (app!._instance as unknown as {setupState: Record<string, unknown>}).setupState
  afterEach(() => { app?.unmount(); app = undefined; vi.useRealTimers() })

  it('withdraws a confirmation when the confirmed copy is gone and the main file takes its place', async () => {
    vi.useFakeTimers()
    const job = (value: string) => ({data: [{id: 'j', createdAt: '2026-01-01T00:00:00.000Z', state: value,
      items: [{id: 'i', kind: 'delete', state: value, mediaId: 1, bytes: 0, total: 0}]}]})
    api.jobs.mockResolvedValue(job('running'))
    api.sources.mockResolvedValue(lookup({copies: [copy('main', true), copy('b', false)], info: info('b', 'b')}))
    await open('delete', {copyId: 'b'})
    state().confirmDelete = true
    await settle()
    expect(submitDisabled()).toBe(false)

    api.jobs.mockResolvedValue(job('completed'))
    api.sources.mockResolvedValue(lookup({copies: [copy('main', true)], info: info('main')}))
    await vi.advanceTimersByTimeAsync(1000)
    await settle()
    expect((state().source as {path: string}).path).toBe('/v/main.mp4')
    expect(submitDisabled()).toBe(true)
  })

  it('keeps the requested action when the main file is out of reach', async () => {
    api.jobs.mockResolvedValue({data: []})
    api.sources.mockResolvedValue(lookup({copies: [copy('main', true), copy('b', false)], error: 'not_found'}))
    root = document.createElement('div')
    app = createApp(DialogOriginalOperations, {modelValue: true, mediaIds: [1], initialKind: 'move'})
    app.mount(root)
    await settle()
    expect(state().kind).toBe('move')
  })
})
