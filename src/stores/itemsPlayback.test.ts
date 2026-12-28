import {beforeEach, describe, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {useItemsStore} from './items'
import {useSettingsStore} from './settings'
import {fetchPlayableInfo} from '@/services/transcodeService'
import {openPath} from '@/services/shellService'
import {canOpenSeparatePlayer, openSeparatePlayer} from '@/utils/playerWindow'
import {stashPlayVideo} from '@/utils/playerShellState'
import {isMediaNowPlaying, resetNowPlayingMediaForTests} from '@/utils/nowPlayingMedia'

vi.mock('@/services/similarRadio', () => ({noteExternalPlayVideo: vi.fn()}))
vi.mock('@/services/transcodeService', () => ({fetchPlayableInfo: vi.fn()}))
vi.mock('@/services/shellService', () => ({openPath: vi.fn()}))
vi.mock('@/utils/playerShellState', () => ({stashPlayVideo: vi.fn()}))
vi.mock('@/utils/playerWindow', () => ({canOpenSeparatePlayer: vi.fn(() => false), openSeparatePlayer: vi.fn(() => true)}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({mediaTypes: []})}))

beforeEach(() => {
  setActivePinia(createPinia())
  vi.clearAllMocks()
  resetNowPlayingMediaForTests()
  vi.mocked(canOpenSeparatePlayer).mockReturnValue(false)
  useSettingsStore().openUnsupportedVideoInSystemPlayer = '1'
  useSettingsStore().count_number_of_views = '0'
  vi.spyOn(HTMLMediaElement.prototype, 'canPlayType').mockReturnValue('')
  vi.mocked(fetchPlayableInfo).mockResolvedValue({mode: 'direct', playability: {videoCodec: 'mpeg2video'}})
})

const video = {id: 7, path: '/tmp/movie.mkv'}

describe('automatic external playback', () => {
  it('opens unsupported local video in the system player', async () => {
    await useItemsStore().playVideo({video, trustPath: true})
    expect(openPath).toHaveBeenCalledWith(video.path)
    expect(stashPlayVideo).not.toHaveBeenCalled()
  })
  it('marks the video as playing, and unmarks it when the player fails to open', async () => {
    await useItemsStore().playVideo({video, trustPath: true})
    expect(isMediaNowPlaying(video.id)).toBe(true)
    vi.mocked(openPath).mockRejectedValueOnce(new Error('No application'))
    await expect(useItemsStore().playVideo({video, trustPath: true})).rejects.toThrow('No application')
    expect(isMediaNowPlaying(video.id)).toBe(false)
  })
  it('does not probe a file whose extension already rules out the browser', async () => {
    const avi = {id: 8, path: '/tmp/Movie.AVI'}
    await useItemsStore().playVideo({video: avi, trustPath: true})
    expect(fetchPlayableInfo).not.toHaveBeenCalled()
    expect(openPath).toHaveBeenCalledWith(avi.path)
  })
  it('does not probe when the library already knows an unsupported codec', async () => {
    const store = useItemsStore()
    vi.spyOn(store, 'resolveMediaById').mockReturnValue({...video, codec: 'hevc'} as never)
    await store.playVideo({video, trustPath: true})
    expect(fetchPlayableInfo).not.toHaveBeenCalled()
    expect(openPath).toHaveBeenCalledWith(video.path)
  })
  it('honors explicit built-in playback', async () => {
    await useItemsStore().playVideo({video, trustPath: true, player: 'builtin'})
    expect(fetchPlayableInfo).not.toHaveBeenCalled()
    expect(openPath).not.toHaveBeenCalled()
    expect(stashPlayVideo).toHaveBeenCalled()
  })
  it('keeps the built-in player when probing fails', async () => {
    vi.mocked(fetchPlayableInfo).mockRejectedValue(new Error('Probe unavailable'))
    await useItemsStore().playVideo({video, trustPath: true})
    expect(openPath).not.toHaveBeenCalled()
    expect(stashPlayVideo).toHaveBeenCalled()
  })
  it('does not probe when automatic external playback is disabled', async () => {
    useSettingsStore().openUnsupportedVideoInSystemPlayer = '0'
    await useItemsStore().playVideo({video, trustPath: true})
    expect(fetchPlayableInfo).not.toHaveBeenCalled()
    expect(openPath).not.toHaveBeenCalled()
  })
})

describe('automatic playback in the separate window', () => {
  beforeEach(() => {
    vi.mocked(canOpenSeparatePlayer).mockReturnValue(true)
    useSettingsStore().open_player_in_separate_window = '0'
    useSettingsStore().openUnsupportedVideoInSeparateWindow = '1'
  })

  it('opens an unsupported video there, ahead of the system player', async () => {
    await useItemsStore().playVideo({video, trustPath: true})
    expect(openSeparatePlayer).toHaveBeenCalled()
    expect(openPath).not.toHaveBeenCalled()
    expect(stashPlayVideo).not.toHaveBeenCalled()
  })
  it('keeps supported videos in the built-in player', async () => {
    vi.mocked(fetchPlayableInfo).mockResolvedValue({mode: 'direct', playability: {}})
    await useItemsStore().playVideo({video, trustPath: true})
    expect(openSeparatePlayer).not.toHaveBeenCalled()
    expect(stashPlayVideo).toHaveBeenCalled()
  })
  it('falls back to the system player choice outside Electron', async () => {
    vi.mocked(canOpenSeparatePlayer).mockReturnValue(false)
    await useItemsStore().playVideo({video, trustPath: true})
    expect(openSeparatePlayer).not.toHaveBeenCalled()
    expect(openPath).toHaveBeenCalledWith(video.path)
  })
})
