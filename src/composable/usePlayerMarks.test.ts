import {createApp, nextTick} from 'vue'
import {createPinia, setActivePinia} from 'pinia'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {useAppStore} from '@/stores/app'
import {usePlayerStore} from '@/stores/player'
import {usePlayerMarks} from '@/composable/usePlayerMarks'
import {loadMarkImageDisplayUrl} from '@/utils/markThumb'
import {useEventBus} from '@/utils/eventBus'
import type {PlayerMark} from '@/types/player'

vi.mock('@/services/fileService', async (original) => ({
  ...await original<typeof import('@/services/fileService')>(),
  checkFileExists: vi.fn(async () => true),
}))
vi.mock('@/utils/markThumb', () => ({
  ensureMarkThumb: vi.fn(async () => 'exists'),
  getMarkImagePath: (root: string, id: number) => `${root}/${id}.jpg`,
  loadMarkImageDisplayUrl: vi.fn(async ({markId}: {markId: number}) => `thumb-${markId}`),
}))

const settle = () => new Promise(resolve => setTimeout(resolve, 0))

describe('mark thumbs in the player sidebar', () => {
  let app: ReturnType<typeof createApp>
  let player: ReturnType<typeof usePlayerStore>
  beforeEach(async () => {
    vi.clearAllMocks()
    const pinia = createPinia()
    setActivePinia(pinia)
    useAppStore().mediaPath = '/media'
    player = usePlayerStore()
    app = createApp({setup() { usePlayerMarks({emit: vi.fn() as never}); return () => null }})
    app.use(pinia)
    app.mount(document.createElement('div'))
    player.marks = [1, 2, 3].map(id => ({id, time: id, type: 'favorite'}) as PlayerMark)
    await nextTick()
    await settle()
  })
  afterEach(() => app.unmount())

  it('loads nothing until the sidebar is opened', async () => {
    expect(loadMarkImageDisplayUrl).not.toHaveBeenCalled()
    player.marksVisible = true
    await nextTick()
    await settle()
    expect(loadMarkImageDisplayUrl).toHaveBeenCalledTimes(3)
  })

  it('reloads only the mark whose image changed', async () => {
    player.marksVisible = true
    await nextTick()
    await settle()
    vi.mocked(loadMarkImageDisplayUrl).mockClear()
    useEventBus().emit('updateMarkImage', 2)
    await settle()
    expect(loadMarkImageDisplayUrl).toHaveBeenCalledOnce()
    expect(loadMarkImageDisplayUrl).toHaveBeenCalledWith(expect.objectContaining({markId: 2}))
  })
})
