import {expect, it, vi} from 'vitest'
import {createApp, h} from 'vue'
import SettingsOpenDataFolder from './SettingsOpenDataFolder.vue'
import {copyToClipboard} from '@/utils/copyToClipboard'
import {openPath} from '@/services/shellService'

vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: {render: () => h('button')}}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: {render: () => h('span')}}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({dbPath: '/data/My Library'})}))
vi.mock('@/utils/copyToClipboard', () => ({copyToClipboard: vi.fn()}))
vi.mock('@/services/shellService', () => ({openPath: vi.fn()}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))

it('copies and opens the displayed active directory', () => {
  const root = document.createElement('div')
  const app = createApp(SettingsOpenDataFolder)
  app.mount(root)
  try {
    expect(root.querySelector('bdi')?.textContent).toBe('/data/My Library')
    root.querySelector<HTMLButtonElement>('[aria-label="common.copy_path"]')!.click()
    expect(copyToClipboard).toHaveBeenCalledWith('/data/My Library', {successText: 'common.copied'})
    root.querySelector<HTMLButtonElement>('.data-folder__action')!.click()
    expect(openPath).toHaveBeenCalledWith('/data/My Library', false)
  } finally {
    app.unmount()
  }
})
