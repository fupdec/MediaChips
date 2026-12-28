import {createApp, ref} from 'vue'
import {createPinia, setActivePinia} from 'pinia'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {usePlayerStore} from '@/stores/player'
import {usePlayerPlayback} from '@/composable/usePlayerPlayback'
import type {MediaItem, PlayerPlaylistItem} from '@/types/stores'

vi.mock('vue-i18n', async (original) => ({
  ...await original<typeof import('vue-i18n')>(),
  useI18n: () => ({t: (key: string) => key}),
}))

describe('player state follows the media element', () => {
  let app: ReturnType<typeof createApp>
  let player: ReturnType<typeof usePlayerStore>
  let video: HTMLVideoElement
  let element: {paused: boolean; ended: boolean}
  const next = vi.fn()

  const emit = (name: string, state: Partial<typeof element>) => {
    Object.assign(element, state)
    video.dispatchEvent(new Event(name))
  }

  beforeEach(() => {
    vi.clearAllMocks()
    const pinia = createPinia()
    setActivePinia(pinia)
    player = usePlayerStore()
    video = document.createElement('video')
    element = {paused: false, ended: false}
    Object.defineProperty(video, 'paused', {get: () => element.paused})
    Object.defineProperty(video, 'ended', {get: () => element.ended})
    vi.spyOn(video, 'pause').mockImplementation(() => { element.paused = true })
    vi.spyOn(video, 'load').mockImplementation(() => {})
    vi.spyOn(video, 'play').mockImplementation(async () => { element.paused = false })
    app = createApp({
      setup() {
        const playback = usePlayerPlayback({
          isReady: ref(true), videoPlayer: ref(video), controls: ref({next}), marks: ref(null),
          isPlayerWindow: ref(false), updateItemVideo: vi.fn(), updatePlayerWindowTitle: vi.fn(),
        } as never)
        playback.bindVideoElement(video)
        return () => null
      },
    })
    app.use(pinia)
    app.mount(document.createElement('div'))
    player.media = {id: 1, path: '/tmp/a.mp4'} as MediaItem
    player.playlist = [1, 2].map(id => ({id, key: String(id), path: `/tmp/${id}.mp4`}) as PlayerPlaylistItem)
    player.active = true
    player.paused = false
  })
  afterEach(() => {
    app.unmount()
    clearTimeout(player.statusTimeout)
    clearInterval(player.currentTimeTimeout)
  })

  it('shows a pause and a resume made outside the player (media keys, picture-in-picture)', () => {
    emit('pause', {paused: true})
    expect(player.paused).toBe(true)
    emit('playing', {paused: false})
    expect(player.paused).toBe(false)
  })

  it('ignores element events while a video is opening', () => {
    player.mediaOpening = true
    emit('pause', {paused: true})
    expect(player.paused).toBe(false)
  })

  it('plays the next item at the end without showing a pause in between', () => {
    emit('pause', {paused: true, ended: true})
    expect(player.paused).toBe(false)
    emit('ended', {})
    expect(next).toHaveBeenCalledOnce()
    expect(player.paused).toBe(false)
  })

  it('becomes paused after the last item and replays it from the start', () => {
    player.nowPlaying = 1
    player.currentTime = 90
    emit('ended', {paused: true, ended: true})
    expect(next).not.toHaveBeenCalled()
    expect(player.paused).toBe(true)

    video.currentTime = 90
    player.playerPlay()
    expect(video.currentTime).toBe(0)
    expect(video.play).toHaveBeenCalledOnce()
    expect(player.paused).toBe(false)
  })
})
