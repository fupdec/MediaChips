import {afterEach, expect, it, vi} from 'vitest'
import {createApp, nextTick, type App} from 'vue'
import SettingsSourceRootMapping from './SettingsSourceRootMapping.vue'

const {stub, toggle, field, select, button, chip, api} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {
    stub: {setup: (_: unknown, {slots}: any) => () => h('div', slots.default?.())},
    toggle: {
      props: {modelValue: Boolean},
      emits: ['update:modelValue'],
      setup: (props: any, {slots, emit}: any) => () => h('div', {onClick: () => emit('update:modelValue', !props.modelValue)}, slots.label?.()),
    },
    field: {
      props: {modelValue: null, label: String, clearable: Boolean},
      emits: ['update:modelValue'],
      setup: (props: any, {emit}: any) => () => h('div', [
        h('input', {
          'data-label': props.label, value: props.modelValue,
          onInput: (event: Event) => emit('update:modelValue', (event.target as HTMLInputElement).value),
        }),
        // Vuetify emits null when the clear button is clicked.
        props.clearable ? h('button', {'data-clear': props.label, onClick: () => emit('update:modelValue', null)}) : null,
      ]),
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
      props: ['disabled', 'icon', 'prependIcon'],
      setup: (props: any, {slots, attrs}: any) => () => h('button', {disabled: props.disabled, ...attrs}, [
        !props.icon && props.prependIcon ? h('i', {class: props.prependIcon}) : null,
        // Vuetify renders the icon prop only when no default slot overrides it.
        !slots.default && props.icon ? h('i', {class: props.icon}) : slots.default?.(),
      ]),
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
vi.mock('vuetify/lib/components/VSwitch/index.mjs', () => ({VSwitch: toggle}))
vi.mock('vuetify/lib/components/VList/index.mjs', () => ({VListItem: stub}))
vi.mock('vuetify/lib/components/VTooltip/index.mjs', async () => {
  const {h} = await import('vue')
  return {VTooltip: {
    setup: (_: unknown, {slots}: any) => () => h('div', {'data-tooltip': ''}, [slots.activator?.({props: {}}), h('span', {hidden: true}, slots.default?.())]),
  }}
})
vi.mock('vuetify/lib/components/VDialog/index.mjs', async () => {
  const {h} = await import('vue')
  return {VDialog: {props: ['modelValue'], setup: (props: any, {slots}: any) => () => props.modelValue ? h('div', slots.default?.()) : null}}
})
vi.mock('vuetify/lib/components/VCard/index.mjs', () => ({VCard: stub, VCardText: stub}))
vi.mock('@/components/elements/DialogHeader.vue', () => ({default: stub}))
vi.mock('vuetify/lib/directives/index.mjs', () => ({Tooltip: {}}))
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
  expect(host.textContent).toContain('sourceMapping.previous_side')
  expect(host.textContent).toContain('sourceMapping.new_side')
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
  }), expect.objectContaining({timeout: 0}))
  expect(host.querySelector('[data-testid="source-root-mapping-report"]')?.textContent).toContain('3')
})

it('stops a long preview from the button', async () => {
  api.get.mockImplementation(async (url: string) => {
    if (url === '/api/source-mapping') return {data: {sources: []}}
    if (url === '/api/source-mapping/matches') return {data: {suggestions: []}}
    if (url === '/api/nas/connections') return {data: [{id: 'nas-1', name: 'Media', protocol: 'webdav', root: '/'}]}
    if (url === '/api/cloud-accounts') return {data: []}
    if (url === '/api/source-mapping/suggestions') return {data: {volumes: [{rootKey: '/Volumes/Media', label: 'Media'}]}}
    throw new Error(url)
  })
  api.post.mockImplementation((_url: string, _data: unknown, config?: {signal?: AbortSignal}) => new Promise((_resolve, reject) => {
    config?.signal?.addEventListener('abort', () => reject(Object.assign(new Error('canceled'), {code: 'ERR_CANCELED'})))
  }))
  await mount()
  const local = host.querySelector<HTMLInputElement>('[data-label="sourceMapping.local_root"]')
  local!.value = '/Volumes/Media'
  local!.dispatchEvent(new Event('input'))
  await flush()
  const preview = [...host.querySelectorAll('button')].find(button => button.textContent?.includes('sourceMapping.preview'))
  preview?.click()
  await flush()
  const stop = host.querySelector<HTMLButtonElement>('[data-testid="source-root-mapping-stop"]')
  expect(stop).toBeTruthy()
  stop?.click()
  await flush()
  expect(host.querySelector('[data-testid="source-root-mapping-stop"]')).toBeNull()
  expect(host.textContent).not.toContain('sourceMapping.failed')
})

it('moves explanations into tooltips and separates suggestion search in the minimal layout', async () => {
  api.get.mockImplementation(async (url: string) => {
    if (url === '/api/source-mapping') return {data: {sources: []}}
    if (url === '/api/source-mapping/matches') return {data: {suggestions: []}}
    if (url === '/api/nas/connections') return {data: [{id: 'nas-1', name: 'Media', protocol: 'webdav', root: '/'}]}
    if (url === '/api/cloud-accounts') return {data: []}
    if (url === '/api/source-mapping/suggestions') return {data: {volumes: []}}
    throw new Error(url)
  })
  const tools = document.createElement('div')
  const list = document.createElement('div')
  host = document.createElement('div')
  document.body.append(host, tools, list)
  const changed = vi.fn()
  api.post.mockResolvedValue({data: {suggestions: [{
    id: 'suggestion-1',
    left: {kind: 'local', rootKey: '/Volumes/Media'},
    right: {kind: 'nas', connectionId: 'nas-1', rootKey: ''},
    matchCount: 4,
    overlap: .8,
  }]}})
  app = createApp(SettingsSourceRootMapping, {
    minimal: true, suggestionsTarget: list, suggestionToolsTarget: tools, onSuggestionsChanged: changed,
  })
  app.directive('tooltip', {})
  try {
    app.mount(host)
    await flush()
    const hints = [...host.querySelectorAll('button.settings-info-hint')].map(button => button.getAttribute('aria-label'))
    expect(hints).toEqual(expect.arrayContaining(['sourceMapping.previous_hint', 'sourceMapping.new_hint sourceMapping.remote_root_hint', 'sourceMapping.sample_hint']))
    expect(host.querySelector('.source-mapping__side-head p')).toBeNull()
    expect(host.querySelector('[data-testid="source-mapping-sample"]')).toBeTruthy()

    tools.querySelector<HTMLButtonElement>('button')!.click()
    await flush()
    expect(list.textContent).toContain('/Volumes/Media')
    expect(list.textContent).toContain('80%')
    expect(changed).toHaveBeenLastCalledWith(1, true)
  } finally {
    tools.remove()
    list.remove()
  }
})

it.each([true, false])('shows the stop icon while searching for suggestions (minimal: %s)', async minimal => {
  api.get.mockImplementation(async (url: string) => {
    if (url === '/api/source-mapping') return {data: {sources: []}}
    if (url === '/api/source-mapping/matches') return {data: {suggestions: []}}
    if (url === '/api/nas/connections' || url === '/api/cloud-accounts') return {data: []}
    if (url === '/api/source-mapping/suggestions') return {data: {volumes: []}}
    throw new Error(url)
  })
  let signal: AbortSignal | undefined
  api.post.mockImplementation((_url: string, _data: unknown, config?: {signal?: AbortSignal}) => new Promise((_resolve, reject) => {
    signal = config?.signal
    signal?.addEventListener('abort', () => reject(Object.assign(new Error('canceled'), {code: 'ERR_CANCELED'})))
  }))
  host = document.createElement('div')
  document.body.append(host)
  app = createApp(SettingsSourceRootMapping, {minimal})
  app.directive('tooltip', {})
  app.mount(host)
  await flush()

  host.querySelector<HTMLButtonElement>('.source-mapping__toolbar-actions button')!.click()
  await flush()
  const stop = host.querySelector<HTMLButtonElement>('[data-testid="source-root-mapping-stop"]')
  expect(stop?.querySelector('.mdi-stop')).toBeTruthy()
  if (minimal) {
    expect(stop?.getAttribute('aria-label')).toBe('common.stop')
    expect(stop?.textContent?.trim()).toBe('')
  } else {
    expect(stop?.textContent?.trim()).toBe('common.stop')
  }
  stop?.click()
  await flush()
  expect(signal?.aborted).toBe(true)
  expect(host.querySelector('[data-testid="source-root-mapping-stop"]')).toBeNull()
})

it.each([true, false])('clears local and remote folder fields (minimal: %s)', async minimal => {
  api.get.mockImplementation(async (url: string) => {
    if (url === '/api/source-mapping') return {data: {sources: []}}
    if (url === '/api/source-mapping/matches') return {data: {suggestions: []}}
    if (url === '/api/nas/connections') return {data: [{id: 'nas-1', name: 'Media', protocol: 'webdav', root: '/'}]}
    if (url === '/api/cloud-accounts') return {data: []}
    if (url === '/api/source-mapping/suggestions') return {data: {volumes: []}}
    throw new Error(url)
  })
  api.post.mockResolvedValue({data: {linked: 0, alreadyLinked: 0, missing: 0, sizeMismatch: 0, occupied: 0, sampleMismatch: 0, items: [], truncated: false}})
  host = document.createElement('div')
  document.body.append(host)
  app = createApp(SettingsSourceRootMapping, {minimal})
  app.directive('tooltip', {})
  const errors: unknown[] = []
  app.config.errorHandler = error => { errors.push(error) }
  app.mount(host)
  await flush()

  const input = (name: string) => host.querySelector<HTMLInputElement>(`[data-label="sourceMapping.${name}"]`)!
  const fill = (name: string, value: string) => {
    input(name).value = value
    input(name).dispatchEvent(new Event('input'))
  }
  const clear = (name: string) => host.querySelector<HTMLButtonElement>(`[data-clear="sourceMapping.${name}"]`)!.click()
  const preview = () => [...host.querySelectorAll('button')].find(button =>
    button.textContent?.includes('sourceMapping.preview') || button.textContent?.includes('common.preview'))!

  fill('local_root', '/Volumes/Recovery')
  fill('remote_root', '/media')
  await flush()
  expect(preview().disabled).toBe(false)

  clear('local_root')
  await flush()
  expect(errors).toEqual([])
  expect(input('local_root').value).toBe('')
  expect(input('remote_root').value).toBe('/media')
  expect(preview().disabled).toBe(true)

  clear('remote_root')
  await flush()
  expect(errors).toEqual([])
  expect(input('remote_root').value).toBe('')

  fill('local_root', '/Volumes/Media')
  await flush()
  preview().click()
  await flush()
  expect(api.post).toHaveBeenCalledWith('/api/source-mapping/preview', expect.objectContaining({
    left: {kind: 'local', rootKey: '/Volumes/Media'},
    right: expect.objectContaining({connectionId: 'nas-1', rootKey: ''}),
  }), expect.anything())
})

it.each([
  ['nas-1', 'nas-2'],
  ['__local__', '__local__'],
  ['nas-1', '__local__'],
])('maps between independently selected sources %s and %s', async (from, to) => {
  api.get.mockImplementation(async (url: string) => {
    if (url === '/api/source-mapping') return {data: {sources: []}}
    if (url === '/api/source-mapping/matches') return {data: {suggestions: []}}
    if (url === '/api/nas/connections') return {data: from === '__local__' && to === '__local__' ? [] : [
      {id: 'nas-1', name: 'Old NAS', protocol: 'sftp', root: '/'},
      {id: 'nas-2', name: 'New NAS', protocol: 'webdav', root: '/'},
    ]}
    if (url === '/api/cloud-accounts') return {data: []}
    if (url === '/api/source-mapping/suggestions') return {data: {volumes: []}}
    throw new Error(url)
  })
  const result = {linked: 1, alreadyLinked: 0, missing: 0, sizeMismatch: 0, occupied: 0, sampleMismatch: 0, items: [], truncated: false}
  api.post.mockImplementation(async (url: string) => ({data: url.endsWith('/confirm') ? {report: result} : result}))
  await mount()

  const selectSource = async (side: string, value: string) => {
    const element = host.querySelector<HTMLSelectElement>(`[data-testid="source-mapping-${side}"] select`)!
    element.value = value
    element.dispatchEvent(new Event('change'))
    await flush()
  }
  const fill = async (side: string, value: string) => {
    const element = host.querySelector<HTMLInputElement>(`[data-testid="source-mapping-${side}"] input`)!
    element.value = value
    element.dispatchEvent(new Event('input'))
    await flush()
  }
  await selectSource('left', from)
  await selectSource('right', to)
  await fill('left', '/old')
  await fill('right', '/new')
  const alias = (source: string, root: string) => source === '__local__'
    ? {kind: 'local', rootKey: root} : {kind: 'nas', connectionId: source, rootKey: root}
  const button = (name: string) => [...host.querySelectorAll('button')].find(element => element.textContent?.includes(name))!
  expect(button('sourceMapping.preview').disabled).toBe(false)
  button('sourceMapping.preview').click()
  await flush()
  const expected = {left: alias(from, '/old'), right: alias(to, '/new'), direction: 'forward', sample: false}
  expect(api.post).toHaveBeenCalledWith('/api/source-mapping/preview', expected, expect.anything())
  button('sourceMapping.confirm').click()
  await flush()
  expect(api.post).toHaveBeenCalledWith('/api/source-mapping/confirm', expected, expect.anything())

  host.querySelector<HTMLButtonElement>('[data-testid="source-mapping-swap"]')!.click()
  await flush()
  expect(button('sourceMapping.confirm').disabled).toBe(true)
  button('sourceMapping.preview').click()
  await flush()
  expect(api.post).toHaveBeenLastCalledWith('/api/source-mapping/preview',
    {...expected, left: expected.right, right: expected.left}, expect.anything())
})

it('requests non-strict matching only when enabled and lists such matches separately', async () => {
  api.get.mockImplementation(async (url: string) => {
    if (url === '/api/source-mapping') return {data: {sources: []}}
    if (url === '/api/source-mapping/matches') return {data: {suggestions: []}}
    if (url === '/api/nas/connections' || url === '/api/cloud-accounts') return {data: []}
    if (url === '/api/source-mapping/suggestions') return {data: {volumes: []}}
    throw new Error(url)
  })
  api.post.mockResolvedValue({data: {
    linked: 1, inexact: 1, alreadyLinked: 0, missing: 0, sizeMismatch: 0, occupied: 0, sampleMismatch: 0, truncated: false,
    items: [{mediaId: 1, relativePath: 'b/clip.mp4', fromPath: '/old/a/clip.mp4', toPath: '/new/b/clip.mp4', status: 'linked', difference: 'path'}],
  }})
  await mount()
  const roots = host.querySelectorAll<HTMLInputElement>('[data-label="sourceMapping.local_root"]')
  for (const [index, value] of ['/old', '/new'].entries()) {
    roots[index].value = value
    roots[index].dispatchEvent(new Event('input'))
  }
  await flush()
  const button = (name: string) => [...host.querySelectorAll('button')].find(element => element.textContent?.includes(name))!
  button('sourceMapping.preview').click()
  await flush()
  expect(api.post.mock.lastCall?.[1]).not.toHaveProperty('loose')

  host.querySelector<HTMLElement>('[data-testid="source-mapping-loose"]')!.click()
  await flush()
  expect(button('sourceMapping.confirm').disabled).toBe(true)
  button('sourceMapping.preview').click()
  await flush()
  expect(api.post.mock.lastCall?.[1]).toMatchObject({loose: true, sample: false})
  const matches = host.querySelector('[data-testid="source-mapping-inexact"]')
  expect(matches?.textContent).toContain('sourceMapping.difference.path')
  expect(matches?.textContent).toContain('/old/a/clip.mp4 → /new/b/clip.mp4')
})

it('replaces a root after showing how many paths change', async () => {
  api.get.mockImplementation(async (url: string) => {
    if (url === '/api/nas/connections') return {data: [{id: 'bf3bd043-6e5f-4288-a6da-557a229e6b75', name: 'Media', protocol: 'webdav', root: '/'}]}
    if (url === '/api/cloud-accounts') return {data: []}
    return {data: {sources: [], suggestions: [], volumes: [{rootKey: '/Volumes/Media', label: 'Media'}]}}
  })
  api.post.mockImplementation(async (url: string) => ({data: url.endsWith('/preview')
    ? {total: 18000, occupied: 0, checked: 12, found: 9, missing: [{path: 'A B/gone.mp4', reason: 'missing'}, {path: 'big.mp4', reason: 'size', savedSize: 10, foundSize: 25}], example: {from: '/Volumes/Media/A B/#1.mp4', to: 'nas://bf3bd043-6e5f-4288-a6da-557a229e6b75/A%20B/%231.mp4'}}
    : {updated: 18000, occupied: 0, checked: 12, found: 12}}))
  await mount()
  ;[...host.querySelectorAll('button')].find(item => item.textContent?.includes('Media'))?.click()
  await flush()
  host.querySelector<HTMLButtonElement>('[data-testid="source-root-replace"]')!.click()
  await flush()
  const summary = host.querySelector('[data-testid="source-root-replace-preview"]')!.textContent!
  expect(summary).toContain(new Intl.NumberFormat().format(18000))
  expect(summary).toContain('9 / 12')
  expect(summary).toContain('sourceMapping.replace.partial:{"missing":3,"checked":12}')
  // The saved URL is shown as a connection name and a plain path.
  expect(summary).toContain('A B/#1.mp4')
  expect(summary).not.toContain('%20')
  expect(summary).not.toContain('nas://')
  expect(host.querySelector('[data-testid="source-root-missing-list"]')).toBeNull()
  host.querySelector<HTMLButtonElement>('[data-testid="source-root-missing-open"]')!.click()
  await flush()
  const missing = host.querySelector('[data-testid="source-root-missing-list"]')!.textContent!
  expect(missing).toContain('gone.mp4')
  expect(missing).toContain('sourceMapping.replace.reasons.missing')
  expect(missing).toContain('sourceMapping.replace.sizes:{"saved":"10","found":"25"}')
  expect(api.post).toHaveBeenCalledTimes(1)
  host.querySelector<HTMLButtonElement>('[data-testid="source-root-replace-apply"]')!.click()
  await flush()
  expect(api.post).toHaveBeenLastCalledWith('/api/source-mapping/replace', {
    left: {kind: 'local', rootKey: '/Volumes/Media'}, right: {kind: 'nas', connectionId: 'bf3bd043-6e5f-4288-a6da-557a229e6b75', rootKey: ''},
  }, expect.objectContaining({timeout: 0}))
  expect(host.querySelector('[data-testid="source-root-replace-done"]')?.textContent).toContain(new Intl.NumberFormat().format(18000))
})
