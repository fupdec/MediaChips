import {expect, it, vi} from 'vitest'
import {createApp, h, inject, nextTick, ref, type Ref} from 'vue'
import type {MediaItem} from '@/types/stores'
import {additionalFileCountKey} from './mediaFileGroups'
import EditPinnedOverview from './EditPinnedOverview.vue'

vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/stores/settings', () => ({useSettingsStore: () => ({locale: 'en'})}))
vi.mock('@/stores/editDialogPanels', async () => {
  const {reactive} = await import('vue')
  return {useEditDialogPanelsStore: () => reactive({overview: true, files: true})}
})
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: 'i'}))
vi.mock('vuetify/lib/components/VProgressLinear/index.mjs', () => ({VProgressLinear: 'progress'}))
vi.mock('vuetify/lib/components/transitions/index.mjs', () => ({VExpandTransition: 'div'}))

it('keeps completion, dates and views on the card and technical details with the path', async () => {
  const host = document.createElement('div')
  const app = createApp(() => h(EditPinnedOverview, {
    item: {codec: 'AV1', views: 0, fps: 24} as MediaItem, isMedia: true, completionStatus: 42,
    presetMeta: ['views', 'codec', 'fps'].map((name, i) => ({
      name, text: name, icon: ['eye-outline', 'filmstrip', 'movie'][i], types: ['media'],
    })),
  }, {files: () => '/movie.mp4'}))
  app.mount(host)
  try {
    const [card, file] = Array.from(host.querySelectorAll('.edit-pinned-overview__surface'), el => el.textContent)
    for (const label of ['42%', 'editing.added', 'views']) {
      expect(card).toContain(label)
      expect(file).not.toContain(label)
    }
    for (const label of ['codec', '/movie.mp4']) {
      expect(file).toContain(label)
      expect(card).not.toContain(label)
    }
    const [cardToggle, fileToggle] = host.querySelectorAll('button')
    fileToggle.click()
    await nextTick()
    expect(fileToggle.getAttribute('aria-expanded')).toBe('false')
    const chips = fileToggle.querySelectorAll('.edit-panel-badge')
    expect(Array.from(chips, chip => chip.getAttribute('title'))).toEqual(['codec: AV1', 'fps: 24'])
    expect(Array.from(chips, chip => chip.querySelector('i')?.textContent)).toEqual(['mdi-filmstrip', 'mdi-movie'])
    expect(cardToggle.getAttribute('aria-expanded')).toBe('true')
    const body = host.querySelectorAll<HTMLElement>('.edit-pinned-overview__body')[1]
    expect(body.style.display).toBe('none')
    fileToggle.click()
    await nextTick()
    expect(body.style.display).not.toBe('none')
    cardToggle.click()
    await nextTick()
    const chip = cardToggle.querySelector('.edit-panel-badge')
    expect(chip?.getAttribute('title')).toBe('views: 0')
    expect(chip?.querySelector('i')?.textContent).toBe('mdi-eye-outline')
    expect(chip?.querySelector('span')?.textContent).toBe('0')
    expect(cardToggle.getAttribute('aria-label')).toContain('views: 0')
  } finally {
    app.unmount()
  }
})

it('keeps the live copy count visible in both states and hides it for a single file', async () => {
  let count!: Ref<number>
  const Files = {
    setup() {
      count = inject(additionalFileCountKey)!
      return () => null
    },
  }
  const host = document.createElement('div')
  const app = createApp(() => h(EditPinnedOverview, {item: {} as MediaItem, isMedia: true}, {files: () => h(Files)}))
  app.mount(host)
  try {
    const toggle = host.querySelectorAll('button')[1]
    const badge = () => toggle.querySelector('.edit-panel-badge')
    expect(badge()).toBeNull()
    count.value = 2
    await nextTick()
    expect(badge()?.getAttribute('title')).toBe('copies.title: 2')
    toggle.click()
    await nextTick()
    expect(badge()?.querySelector('span')?.textContent).toBe('2')
    expect(toggle.getAttribute('aria-label')).toContain('copies.title: 2')
    count.value = 0
    await nextTick()
    expect(badge()).toBeNull()
  } finally {
    app.unmount()
  }
})

it('opens a collapsed file block and brings it into view', async () => {
  const host = document.createElement('div')
  const view = ref<{showFiles: () => void} | null>(null)
  const app = createApp(() => h(EditPinnedOverview, {
    ref: view, item: {} as MediaItem, isMedia: true, completionStatus: 0, presetMeta: [],
  }))
  app.mount(host)
  try {
    const block = host.querySelector<HTMLElement>('.edit-pinned-overview__files')!
    block.scrollIntoView = vi.fn()
    const toggle = block.querySelector('button')!
    toggle.click()
    await nextTick()
    expect(toggle.getAttribute('aria-expanded')).toBe('false')
    view.value!.showFiles()
    await nextTick()
    expect(toggle.getAttribute('aria-expanded')).toBe('true')
    expect(block.scrollIntoView).toHaveBeenCalled()
  } finally {
    app.unmount()
  }
})
