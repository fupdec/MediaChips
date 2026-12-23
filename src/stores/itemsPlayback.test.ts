import {beforeEach, describe, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {useItemsStore} from './items'
import {useSettingsStore} from './settings'
import {fetchPlayableInfo} from '@/services/transcodeService'
import {openPath} from '@/services/shellService'
import {stashPlayVideo} from '@/utils/playerShellState'

vi.mock('@/services/similarRadio', () => ({noteExternalPlayVideo: vi.fn()}))
vi.mock('@/services/transcodeService', () => ({fetchPlayableInfo: vi.fn()}))
vi.mock('@/services/shellService', () => ({openPath: vi.fn()}))
vi.mock('@/utils/playerShellState', () => ({stashPlayVideo: vi.fn()}))
vi.mock('@/utils/playerWindow', () => ({canOpenSeparatePlayer: () => false}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({mediaTypes: []})}))

beforeEach(() => {
  setActivePinia(createPinia())
  vi.clearAllMocks()
  useSettingsStore().openUnsupportedVideoInSystemPlayer = '1'
  useSettingsStore().count_number_of_views = '0'
  vi.spyOn(HTMLMediaElement.prototype, 'canPlayType').mockReturnValue('')
  vi.mocked(fetchPlayableInfo).mockResolvedValue({mode: 'direct', playability: {videoCodec: 'mpeg2video'}})
})

const video = {id: 7, path: '/tmp/movie.mpg'}

describe('automatic external playback', () => {
  it('opens unsupported local video in the system player', async () => {
    await useItemsStore().playVideo({video, trustPath: true})
    expect(openPath).toHaveBeenCalledWith(video.path)
    expect(stashPlayVideo).not.toHaveBeenCalled()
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
