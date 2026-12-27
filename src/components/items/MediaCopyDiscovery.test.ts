import {afterEach, beforeAll, expect, it, vi} from 'vitest'
import {createApp, h, nextTick} from 'vue'
import {createVuetify} from 'vuetify'
// @ts-expect-error the prebuilt bundle has no typings; unlike lib/ it does not import CSS files
import {components} from 'vuetify/dist/vuetify.esm.js'
import type {CopyDiscoveryItem, CopyDiscoveryJob} from '@shared/copyDiscovery'
import MediaCopyDiscovery from './MediaCopyDiscovery.vue'

const {api, stub} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {
    api: {list: vi.fn(), confirmRelink: vi.fn(), skipRelink: vi.fn(), choose: vi.fn(), undo: vi.fn(), acceptProposed: vi.fn(), skipProposed: vi.fn()},
    stub: {setup: () => () => h('div')},
  }
})
const real = vi.hoisted(() => async (name: string) => {
  // @ts-expect-error see the import above
  const bundle = await import('vuetify/dist/vuetify.esm.js')
  return Object.fromEntries(Object.entries(bundle.components).filter(([key]) => key.startsWith(name)))
})
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => real('VBtn'))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => real('VIcon'))
vi.mock('vuetify/lib/components/VTooltip/index.mjs', () => real('VTooltip'))
vi.mock('vuetify/lib/components/VAlert/index.mjs', () => real('VAlert'))
vi.mock('vuetify/lib/components/VCheckbox/index.mjs', () => real('VCheckbox'))
vi.mock('vuetify/lib/components/VTextField/index.mjs', () => real('VTextField'))
vi.mock('vuetify/lib/components/VTextarea/index.mjs', () => real('VTextarea'))
vi.mock('vuetify/lib/components/VSheet/index.mjs', () => real('VSheet'))
vi.mock('vuetify/lib/components/VList/index.mjs', () => real('VList'))
vi.mock('vuetify/lib/components/VMenu/index.mjs', () => real('VMenu'))
vi.mock('vuetify/lib/components/VProgressCircular/index.mjs', () => real('VProgressCircular'))
vi.mock('vuetify/lib/components/VVirtualScroll/index.mjs', () => real('VVirtualScroll'))
vi.mock('vuetify/lib/directives/index.mjs', () => ({Tooltip: {}}))
vi.mock('vue-i18n', () => ({useI18n: () => ({
  t: (key: string, values?: Record<string, unknown>) => values ? `${key}:${JSON.stringify(values)}` : key,
  te: () => true,
})}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({dbPath: '', localhost: ''})}))
vi.mock('@/stores/watcher', () => ({useWatcherStore: () => ({folders: []})}))
vi.mock('@/services/apiClient', () => ({apiClient: {get: vi.fn(async (url: string) => {
  if (url === '/api/source-mapping/matches') return {data: {suggestions: []}}
  return {data: []}
}), post: vi.fn()}}))
vi.mock('@/services/typedApi/sourceCatalog', () => ({sourceCatalogApi: {roots: async () => ({data: []})}}))
vi.mock('@/services/nasBrowse', () => ({listNasDirectory: vi.fn(), nasBrowserPath: vi.fn(), nasRelativePath: vi.fn()}))
vi.mock('@/services/driveBrowse', () => ({driveBrowserRoot: '', driveFileIdFromPath: vi.fn(), listDriveDirectory: vi.fn()}))
vi.mock('@/services/cloudFolderBrowse', () => ({listCloudFolders: vi.fn()}))
vi.mock('@/services/typedApi/copyDiscovery', () => ({copyDiscoveryApi: api}))
vi.mock('@/components/dialogs/DialogBrowseFolder.vue', () => ({default: stub}))

beforeAll(() => {
  vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} })
  vi.stubGlobal('visualViewport', new EventTarget())
  Element.prototype.animate ??= (() => ({finished: Promise.resolve(), cancel() {}})) as never
})

let unmount: (() => void) | undefined
afterEach(() => {
  unmount?.()
  unmount = undefined
  document.body.innerHTML = ''
  vi.clearAllMocks()
})

const settle = async () => {
  await nextTick()
  await new Promise(resolve => setTimeout(resolve, 30))
  await nextTick()
}
const item = (id: string, state: CopyDiscoveryItem['state'], extra: Partial<CopyDiscoveryItem> = {}): CopyDiscoveryItem => ({
  id, path: `/new/${id}.mp4`, name: `${id}.mp4`, size: 100, version: 'v1', state,
  candidateIds: [], mediaId: null, copyId: null, error: null, ...extra,
})
const job = (): CopyDiscoveryJob => ({
  id: 'job', state: 'completed', method: 'oshash', triggers: ['import'],
  roots: [{key: '/new/a.mp4'}, {key: '/new/b.mp4'}, {key: '/new/c.mp4'}],
  mediaId: null, createdAt: '2026-10-18', updatedAt: '2026-10-18', error: null, total: 4, truncated: true,
  counts: {relink: 1, proposed: 1, ambiguous: 1, failed: 1},
  items: [
    item('moved', 'relink', {mediaId: 1, candidates: [{id: 1, name: 'Old', path: '/offline/old.mp4'}]}),
    item('proposed', 'proposed', {mediaId: 2}),
    item('ambiguous', 'ambiguous', {candidateIds: [3, 4], candidates: [
      {id: 3, name: 'First card', path: '/library/first.mp4'},
      {id: 4, name: 'Second card', path: '/library/second.mp4'},
    ]}),
    item('failed', 'failed', {error: 'reference_unavailable'}),
  ],
})

async function mount(minimal = true) {
  const data = job()
  api.list.mockResolvedValue({data: [data]})
  for (const action of [api.confirmRelink, api.skipRelink, api.choose, api.undo, api.acceptProposed, api.skipProposed]) {
    action.mockResolvedValue({data})
  }
  const host = document.body.appendChild(document.createElement('div'))
  const app = createApp({render: () => h(components.VApp, null, {
    default: () => h(MediaCopyDiscovery, {minimal, showHeading: false}),
  })})
  app.use(createVuetify())
  app.directive('tooltip', {})
  app.mount(host)
  unmount = () => app.unmount()
  await settle()
  return host
}

it('shows compact relink rows and results with details in a shared tooltip', async () => {
  const host = await mount()
  const relink = host.querySelector<HTMLElement>('.copy-discovery__relink-row')!
  expect(relink.textContent).toContain('old.mp4')
  expect(relink.textContent).toContain('moved.mp4')
  expect(relink.textContent).not.toContain('/offline/old.mp4')
  expect(host.querySelector('.copy-discovery__more')?.textContent).toBe('+2')

  const rows = [...host.querySelectorAll<HTMLElement>('.copy-discovery__result')]
  expect(rows).toHaveLength(4)
  expect(rows[3].textContent).not.toContain('copyDiscovery.errors.reference_unavailable')
  const status = rows[3].querySelector<HTMLElement>('.copy-discovery__result-status')!
  status.dispatchEvent(new MouseEvent('mouseover', {bubbles: true}))
  await settle()
  const tooltip = [...document.querySelectorAll('.v-tooltip.v-overlay--active')].map(node => node.textContent).join('\n')
  expect(tooltip).toContain('copyDiscovery.errors.reference_unavailable')

  relink.querySelector<HTMLElement>('.copy-discovery__relink-paths')!.dispatchEvent(new MouseEvent('mouseover', {bubbles: true}))
  await settle()
  expect([...document.querySelectorAll('.v-tooltip.v-overlay--active')].map(node => node.textContent).join('\n')).toContain('/offline/old.mp4')

  relink.querySelector<HTMLButtonElement>('[aria-label="copyDiscovery.relink_confirm"]')!.click()
  await settle()
  expect(api.confirmRelink).toHaveBeenCalledWith('job', 'moved')
  host.querySelector<HTMLButtonElement>('.copy-discovery__relink-row [aria-label="copyDiscovery.relink_skip"]')!.click()
  await settle()
  expect(api.skipRelink).toHaveBeenCalledWith('job', ['moved'])
})

it('keeps ambiguous candidates in a menu and links the selected card', async () => {
  const host = await mount()
  const menu = host.querySelector<HTMLButtonElement>('[data-testid="copy-discovery-candidates"]')!
  expect(menu.textContent).toContain('2')
  expect(document.querySelector('[aria-label^="copyDiscovery.choose"]')).toBeNull()
  menu.click()
  await settle()
  const choices = [...document.querySelectorAll<HTMLElement>('[aria-label^="copyDiscovery.choose"]')]
  expect(choices).toHaveLength(2)
  choices[1].click()
  await settle()
  expect(api.choose).toHaveBeenCalledWith('job', 'ambiguous', 4)
})

it('keeps the detailed layout when minimal mode is disabled', async () => {
  const host = await mount(false)
  expect(host.querySelector('.copy-discovery__relinks')).toBeNull()
  expect(host.querySelector('.copy-discovery__results')?.textContent).toContain('/new/failed.mp4')
  expect(host.querySelector('.copy-discovery__results')?.textContent).toContain('copyDiscovery.errors.reference_unavailable')
})

it('keeps older history entries collapsed until the user expands them', async () => {
  const first = job()
  const second = {...job(), id: 'older'}
  api.list.mockResolvedValue({data: [first, second]})
  vi.stubGlobal('IntersectionObserver', class { observe() {} unobserve() {} disconnect() {} takeRecords() { return [] } })
  const host = document.body.appendChild(document.createElement('div'))
  const app = createApp({render: () => h(components.VApp, null, {
    default: () => h(MediaCopyDiscovery, {minimal: true, showHeading: false, collapseHistory: true}),
  })})
  app.use(createVuetify({components: {VVirtualScroll: components.VVirtualScroll}}))
  app.directive('tooltip', {})
  app.mount(host)
  unmount = () => app.unmount()
  await settle()
  host.querySelector<HTMLDetailsElement>('.copy-discovery__group')!.open = true
  await settle()

  const summary = host.querySelector('.copy-discovery__summary')!
  expect(summary.querySelector('.copy-discovery__stat-label')?.textContent).toBe('copydiscovery.stats.total')
  const jobs = [...host.querySelectorAll('.copy-discovery__job')]
  expect(jobs).toHaveLength(2)
  expect(jobs[0].classList.contains('copy-discovery__job--collapsed')).toBe(false)
  expect(jobs[1].classList.contains('copy-discovery__job--collapsed')).toBe(true)
  const toggle = jobs[1].querySelector<HTMLButtonElement>('.copy-discovery__job-toggle')!
  toggle.click()
  await settle()
  expect(toggle.getAttribute('aria-expanded')).toBe('true')
  expect(jobs[1].classList.contains('copy-discovery__job--collapsed')).toBe(false)
})
