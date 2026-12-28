import {beforeEach, expect, it, vi} from 'vitest'
import {setOption} from '@/services/settingsService'
import {canOpenSeparatePlayer} from '@/utils/playerWindow'
import {setAlwaysUsePlayer, setUnsupportedVideoPlayer} from './unsupportedVideoPlayer'

vi.mock('@/services/settingsService', () => ({setOption: vi.fn(async () => {})}))
vi.mock('@/utils/playerWindow', () => ({canOpenSeparatePlayer: vi.fn(() => true)}))

beforeEach(() => {
  vi.clearAllMocks()
  vi.mocked(canOpenSeparatePlayer).mockReturnValue(true)
})

const calls = () => vi.mocked(setOption).mock.calls

it('sends unsupported videos to the separate window instead of the system player', () => {
  setUnsupportedVideoPlayer('separate', true)
  expect(calls()).toEqual([
    ['1', 'openUnsupportedVideoInSeparateWindow'],
    ['0', 'openUnsupportedVideoInSystemPlayer'],
    ['0', 'isPlayVideoInSystemPlayer'],
  ])
})

it('keeps the separate window for other videos when the system player takes unsupported ones', () => {
  setUnsupportedVideoPlayer('system', true)
  expect(calls()).toEqual([
    ['1', 'openUnsupportedVideoInSystemPlayer'],
    ['0', 'openUnsupportedVideoInSeparateWindow'],
  ])
})

it.each([
  ['separate', ['open_player_in_separate_window', 'isPlayVideoInSystemPlayer', 'openUnsupportedVideoInSystemPlayer']],
  ['system', ['isPlayVideoInSystemPlayer', 'open_player_in_separate_window', 'openUnsupportedVideoInSeparateWindow']],
] as const)('drops both choices of the other player when always using %s', (player, [own, ...others]) => {
  setAlwaysUsePlayer(player, true)
  expect(calls()).toEqual([['1', own], ...others.map(option => ['0', option])])
})

it('changes only its own option when "always" is turned off', () => {
  setAlwaysUsePlayer('system', false)
  expect(calls()).toEqual([['0', 'isPlayVideoInSystemPlayer']])
})

it('leaves the other choice alone when disabling', () => {
  setUnsupportedVideoPlayer('separate', false)
  expect(vi.mocked(setOption).mock.calls).toEqual([['0', 'openUnsupportedVideoInSeparateWindow']])
})

it('does not reset the desktop choice from a browser', () => {
  vi.mocked(canOpenSeparatePlayer).mockReturnValue(false)
  setUnsupportedVideoPlayer('system', true)
  expect(vi.mocked(setOption).mock.calls).toEqual([['1', 'openUnsupportedVideoInSystemPlayer']])
  vi.mocked(setOption).mockClear()
  setAlwaysUsePlayer('system', true)
  expect(calls()).toEqual([['1', 'isPlayVideoInSystemPlayer']])
})
