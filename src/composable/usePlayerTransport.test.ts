import {createPinia, setActivePinia} from 'pinia'
import {createApp, defineComponent, h} from 'vue'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {usePlayerStore} from '@/stores/player'
import {usePlayerTransport} from '@/composable/usePlayerTransport'

const mocks = vi.hoisted(() => ({
  query: {} as Record<string, string>,
  openMediaList: vi.fn(async () => undefined),
  needsPlayerFrame: vi.fn(),
  saveFrame: vi.fn(async () => true),
  createThumb: vi.fn(async () => undefined),
}))

vi.mock('vue-router', async (original) => ({
  ...await original<typeof import('vue-router')>(),
  useRoute: () => ({query: mocks.query}),
}))
vi.mock('vue-i18n', async (original) => ({
  ...await original<typeof import('vue-i18n')>(),
  useI18n: () => ({t: (key: string) => key}),
}))
vi.mock('vuetify', async (original) => ({
  ...await original<typeof import('vuetify')>(),
  useDisplay: () => ({xs: {value: false}, xl: {value: false}, mdAndDown: {value: false}, smAndDown: {value: false}}),
}))
vi.mock('@/services/playerFrameSource', () => ({needsPlayerFrame: mocks.needsPlayerFrame}))
vi.mock('@/services/webVideoFrames', () => ({saveWebVideoCurrentFrame: mocks.saveFrame}))
vi.mock('@/services/notificationService', () => ({setNotification: vi.fn()}))
vi.mock('@/services/fileService', async (original) => ({
  ...await original<typeof import('@/services/fileService')>(),
  createThumb: mocks.createThumb,
}))
vi.mock('@/utils/openMediaList', () => ({useOpenMediaList: () => ({openMediaList: mocks.openMediaList})}))

describe('usePlayerTransport show in library', () => {
  const send = vi.fn()
  const emit = vi.fn()
  let app: ReturnType<typeof createApp> | null = null

  function mountTransport() {
    let transport!: ReturnType<typeof usePlayerTransport>
    const pinia = createPinia()
    setActivePinia(pinia)
    app = createApp(defineComponent({
      setup() {
        transport = usePlayerTransport({emit: emit as never, jumpToMark: vi.fn()})
        return () => h('div')
      },
    }))
    app.use(pinia)
    app.mount(document.createElement('div'))
    const player = usePlayerStore()
    player.playlist = [{id: 7, mediaTypeId: 2, name: 'Clip'}] as never
    player.nowPlaying = 0
    return transport
  }

  beforeEach(() => {
    vi.clearAllMocks()
    mocks.query = {}
    window.matchMedia = vi.fn(() => ({
      matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn(),
    })) as never
    window.electronAPI = {send} as never
  })

  afterEach(() => {
    app?.unmount()
    app = null
    delete window.electronAPI
  })

  it('asks the main window instead of navigating the separate player window', async () => {
    mocks.query = {player: 'true'}
    await mountTransport().showInLibrary()

    expect(send).toHaveBeenCalledWith('showInLibrary', {id: 7, mediaTypeId: 2, name: 'Clip'})
    expect(mocks.openMediaList).not.toHaveBeenCalled()
  })

  it('closes the built-in player and opens the list in the same window', async () => {
    await mountTransport().showInLibrary()

    expect(emit).toHaveBeenCalledWith('close')
    expect(mocks.openMediaList).toHaveBeenCalledWith({
      mediaTypeId: 2, ids: [7], scope: {kind: 'fromPlayer', label: 'Clip'},
    })
    expect(send).not.toHaveBeenCalled()
  })

  it.each([[true, 1, 0], [false, 0, 1]])('sets the thumb from the player when the file is unavailable: %s', async (unavailable, frames, files) => {
    mocks.needsPlayerFrame.mockResolvedValue(unavailable)
    const transport = mountTransport()
    const player = usePlayerStore()
    player.playlist = [{id: 7, name: 'Clip', path: '/Volumes/nas/clip.avi', hasCopies: true}] as never
    player.media = player.playlist[0] as never
    await transport.setAsThumb()
    clearTimeout(player.statusTimeout)
    expect(mocks.saveFrame).toHaveBeenCalledTimes(frames)
    expect(mocks.createThumb).toHaveBeenCalledTimes(files)
    expect(emit).toHaveBeenCalledWith('updateVideo', 7)
  })
})
