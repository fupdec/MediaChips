import {expect, it, vi} from 'vitest'
import {createApp, h, nextTick, reactive} from 'vue'
import type {MediaItem} from '@/types/stores'
import ItemPreviewComic from './ItemPreviewComic.vue'

vi.mock('@/stores/app', () => ({useAppStore: () => ({})}))
vi.mock('@/stores/items', () => ({useItemsStore: () => ({view: 1})}))
vi.mock('@/services/fileService', () => ({}))
vi.mock('@/services/comicCovers', () => ({}))
vi.mock('@/utils/openComic', () => ({}))
vi.mock('@/utils/thumbSource', () => ({}))
vi.mock('./MediaThumbPlaceholder.vue', () => ({default: {template: '<div/>'}}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('vuetify/lib/components/VImg/index.mjs', () => ({VImg: {template: '<img/>'}}))
vi.mock('vuetify/directives', () => ({Tooltip: {}, Ripple: {}}))
vi.mock('vuetify/lib/components/VResponsive/index.mjs', () => ({
  VResponsive: {template: '<div><slot/></div>'},
}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: {template: '<i/>'}}))

it('groups the finished check with the page count and keeps reading progress check-free', async () => {
  const media = reactive({pageCount: 7, currentPage: 3, comicFinished: 1} as MediaItem)
  const host = document.createElement('div')
  const app = createApp({render: () => h(ItemPreviewComic, {media})})
  app.mount(host)
  try {
    const badge = host.querySelector('.comic-preview-container__pages')!
    expect(badge.querySelector('[icon="mdi-check-circle"]')).toBeTruthy()
    expect(badge.textContent?.trim()).toBe('7')
    media.comicFinished = 0
    await nextTick()
    expect(host.querySelector('[icon="mdi-check-circle"]')).toBeNull()
    expect(badge.textContent?.trim()).toBe('4 / 7')
  } finally {
    app.unmount()
  }
})
