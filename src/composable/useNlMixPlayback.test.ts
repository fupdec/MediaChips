import {beforeEach, describe, expect, it, vi} from 'vitest'
import {ref} from 'vue'

const {resolveNlPlaylistMix, playNlPlaylistMix, saveNlPlaylistMix, setNotification, openMediaList} = vi.hoisted(() => ({
  resolveNlPlaylistMix: vi.fn(),
  playNlPlaylistMix: vi.fn(),
  saveNlPlaylistMix: vi.fn(),
  setNotification: vi.fn(),
  openMediaList: vi.fn(),
}))

vi.mock('@/services/nlPlaylistMix', () => ({
  resolveNlPlaylistMix,
  playNlPlaylistMix,
  saveNlPlaylistMix,
  nlMixSourceMessageKey: (source: string) => `source_${source}`,
  formatNlMixSeekTime: (seconds: number) => `${seconds}s`,
}))
vi.mock('@/services/notificationService', () => ({setNotification}))
vi.mock('@/utils/openMediaList', () => ({useOpenMediaList: () => ({openMediaList})}))

import {useNlMixPlayback} from './useNlMixPlayback'

const mix = {videos: [{id: 1}, {id: 2}], ids: [1, 2], filters: [], phrase: 'beach', source: 'semantic'}

function setup(query = 'beach at sunset') {
  const onStart = vi.fn()
  const playback = useNlMixPlayback({t: (key) => key, query: ref(query), mediaTypeId: () => 3, onStart})
  return {...playback, onStart}
}

function action(id: string) {
  const options = setNotification.mock.calls.at(-1)?.[0]
  return options.actions.find((entry: {id: string}) => entry.id === id).action
}

beforeEach(() => {
  vi.resetAllMocks()
})

describe('useNlMixPlayback', () => {
  it('does nothing for an empty query', async () => {
    await setup('   ').playAsMix()
    expect(resolveNlPlaylistMix).not.toHaveBeenCalled()
  })

  it('says so when the phrase matches nothing and keeps the palette open', async () => {
    resolveNlPlaylistMix.mockResolvedValue({...mix, videos: []})
    const {playAsMix, onStart, busy} = setup()
    await playAsMix()
    expect(resolveNlPlaylistMix).toHaveBeenCalledWith('beach at sunset', {mediaTypeId: 3})
    expect(onStart).not.toHaveBeenCalled()
    expect(setNotification).toHaveBeenCalledWith(expect.objectContaining({type: 'info', text: 'playlists.mix_empty'}))
    expect(busy.value).toBe(false)
  })

  it('plays the mix and offers to show the list or save it', async () => {
    resolveNlPlaylistMix.mockResolvedValue(mix)
    playNlPlaylistMix.mockResolvedValue({played: true, seekTime: 42})
    saveNlPlaylistMix.mockResolvedValue({kind: 'smart', name: 'Beach'})
    const {playAsMix, onStart} = setup()
    await playAsMix()
    expect(onStart).toHaveBeenCalledTimes(1)
    expect(setNotification).toHaveBeenLastCalledWith(expect.objectContaining({
      type: 'success',
      text: 'playlists.source_semantic · playlists.mix_playing_at',
    }))
    action('nl-mix-show-list')()
    expect(openMediaList).toHaveBeenCalledWith({
      mediaTypeId: 3, ids: [1, 2], filters: undefined, scope: {kind: 'semantic', label: 'beach'},
    })
    await action('nl-mix-save')()
    expect(setNotification).toHaveBeenLastCalledWith(expect.objectContaining({text: 'playlists.mix_saved_smart'}))
  })

  it('reports a playback that could not start', async () => {
    resolveNlPlaylistMix.mockResolvedValue(mix)
    playNlPlaylistMix.mockResolvedValue({played: false, seekTime: 0})
    await setup().playAsMix()
    expect(setNotification).toHaveBeenCalledWith(expect.objectContaining({type: 'error', text: 'playlists.preparing_playback_failed'}))
  })

  it('reports a failure to build the mix and frees the button', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    resolveNlPlaylistMix.mockRejectedValue(new Error('model offline'))
    const {playAsMix, busy} = setup()
    await playAsMix()
    expect(setNotification).toHaveBeenCalledWith(expect.objectContaining({type: 'error', text: 'model offline'}))
    expect(busy.value).toBe(false)
  })
})
