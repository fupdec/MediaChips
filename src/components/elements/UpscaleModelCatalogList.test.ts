import {afterEach, expect, it, vi} from 'vitest'
import {createApp, nextTick, type App} from 'vue'
import UpscaleModelCatalogList from './UpscaleModelCatalogList.vue'
import {UPSCALE_MODEL_CATALOG} from '@shared/upscaleModelCatalog'

const {stub, button, tooltip} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {
    stub: {setup: (_: unknown, {slots}: any) => () => h('span', slots.default?.())},
    button: {setup: (_: unknown, {slots}: any) => () => h('button', slots.default?.())},
    tooltip: {setup: (_: unknown, {slots}: any) => () => h('span', [slots.activator?.({props: {}}), h('span', {'data-tooltip': ''}, slots.default?.())])},
  }
})

vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: button}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: stub}))
vi.mock('vuetify/lib/components/VProgressCircular/index.mjs', () => ({VProgressCircular: stub}))
vi.mock('vuetify/lib/components/VProgressLinear/index.mjs', () => ({VProgressLinear: stub}))
vi.mock('vuetify/lib/components/VTooltip/index.mjs', () => ({VTooltip: tooltip}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/services/notificationService', () => ({setNotification: vi.fn()}))
vi.mock('@/services/upscaleCustomModels', async () => {
  const {ref} = await import('vue')
  return {
    deleteUpscaleCatalogModel: vi.fn(),
    downloadUpscaleCatalogModel: vi.fn(async () => {}),
    formatModelSizeMb: (bytes: number) => String(bytes),
    upscaleCatalogStatus: ref({
      general_v3: {key: 'general_v3', installed: true},
      hfa2k: {key: 'hfa2k', installed: false, downloading: true, downloadPercent: 40},
    }),
  }
})

let app: App | undefined
let host: HTMLDivElement
afterEach(() => { app?.unmount(); app = undefined; host?.remove() })

async function setup(compact: boolean) {
  host = document.createElement('div')
  document.body.append(host)
  app = createApp(UpscaleModelCatalogList, {compact, manage: compact, showDefaults: compact})
  app.mount(host)
  await nextTick()
}

it('keeps compact model details in hints and preserves model actions', async () => {
  await setup(true)
  const rows = [...host.querySelectorAll('.model-catalog__item')]
  expect(rows).toHaveLength(UPSCALE_MODEL_CATALOG.length)

  const first = rows[0]!
  const hint = first.querySelector('[data-tooltip]')!.textContent || ''
  expect(hint).toContain('upscale_models.catalog.general_v3')
  expect(hint).toContain('upscale_models.tag_video')
  expect(hint).toContain('upscale_models.state_installed')
  expect(hint).toContain(UPSCALE_MODEL_CATALOG[0]!.license)
  expect(first.querySelector('[aria-label="upscale_models.delete"]')).not.toBeNull()

  const downloading = rows.find(row => row.classList.contains('is-downloading'))!
  expect(downloading.textContent).toContain('upscale_models.state_downloading_percent')
  expect(downloading.querySelector('[aria-label="upscale_models.cancel_download"]')).not.toBeNull()

  const restricted = rows.find(row => row.textContent?.includes('4x UltraSharp'))!
  expect(restricted.querySelector('.model-catalog__badge--warning')?.textContent).toContain('upscale_models.non_commercial')

  const {downloadUpscaleCatalogModel} = await import('@/services/upscaleCustomModels')
  ;[...restricted.querySelectorAll('button')].find(item => item.textContent?.includes('upscale_models.download'))!.click()
  expect(downloadUpscaleCatalogModel).toHaveBeenCalledWith('ultrasharp')
})

it('keeps full model details in the standard catalog', async () => {
  await setup(false)
  const first = host.querySelector('.model-catalog__item')!
  expect(first.querySelector('.model-catalog__description')?.textContent).toBe('upscale_models.catalog.general_v3')
  expect(first.querySelector('.model-catalog__state')?.textContent).toContain('upscale_models.state_installed')
  expect(first.textContent).toContain('upscale_models.tag_video')
})
