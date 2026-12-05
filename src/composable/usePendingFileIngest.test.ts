import {beforeEach, describe, expect, it, vi} from 'vitest'
import {ref} from 'vue'
import type {MediaItem} from '@/types/stores'
import type {FsBrowseEntry} from '@/components/folders/FsBrowseEntry'
import type {PresenceFilter} from '@shared/unifiedFolderBrowse'

const {api, tasks, importRemoteFile, setNotification, ensureCanImportMedia} = vi.hoisted(() => ({
  api: {
    getMediaBasics: vi.fn(),
    addMedia: vi.fn(),
    parsePathTags: vi.fn(),
    postTagsInMedia: vi.fn(),
  },
  tasks: {mediaAdding: {is_parsing: false, is_check_duplicates: true}},
  importRemoteFile: vi.fn(),
  setNotification: vi.fn(),
  ensureCanImportMedia: vi.fn(),
}))

vi.mock('@/services/typedApi', () => ({typedApi: api}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({mediaTypes: [{id: 1, type: 'video', extensions: 'mp4'}]})}))
vi.mock('@/stores/tasks', () => ({useTasksStore: () => tasks}))
vi.mock('@/services/foldersRemote', () => ({
  importRemoteFile,
  isRemoteMediaPath: (path: string) => path.startsWith('nas://'),
}))
vi.mock('@/services/notificationService', () => ({setNotification}))
vi.mock('@/composable/useFreeLibraryGate', () => ({useFreeLibraryGate: () => ({ensureCanImportMedia})}))

import {usePendingFileIngest} from './usePendingFileIngest'

const card = (id: number, path: string) => ({id, path, name: path.split('/').pop()}) as unknown as MediaItem
const pendingEntry = (path: string, mediaId?: number) => ({path, name: path.split('/').pop(), mediaId}) as unknown as FsBrowseEntry

function setup(options: {media?: MediaItem[]; pending?: FsBrowseEntry[]; filter?: PresenceFilter} = {}) {
  const media = ref<MediaItem[]>(options.media || [])
  const pendingFiles = ref<FsBrowseEntry[]>(options.pending || [])
  const onMediaChanged = vi.fn()
  const ingest = usePendingFileIngest({
    t: (key) => key,
    media,
    pendingFiles,
    presenceFilter: ref(options.filter || 'all'),
    onMediaChanged,
  })
  return {...ingest, media, pendingFiles, onMediaChanged}
}

beforeEach(() => {
  vi.resetAllMocks()
  tasks.mediaAdding.is_parsing = false
  ensureCanImportMedia.mockResolvedValue(true)
  api.getMediaBasics.mockImplementation(async ({ids}: {ids: number[]}) => ({data: {items: [card(ids[0], '/v/new.mp4')]}}))
})

describe('usePendingFileIngest', () => {
  it('returns a card already on the page without adding anything', async () => {
    const existing = card(5, '/v/clip.mp4')
    const {ensureInLibrary} = setup({media: [existing]})
    expect(await ensureInLibrary('/v/clip.mp4')).toEqual(existing)
    expect(api.addMedia).not.toHaveBeenCalled()
  })

  it('loads the card of a listed file that the library already knows', async () => {
    const {ensureInLibrary} = setup({pending: [pendingEntry('/v/new.mp4', 9)]})
    expect(await ensureInLibrary('/v/new.mp4')).toMatchObject({id: 9})
    expect(api.addMedia).not.toHaveBeenCalled()
  })

  it('stops when the free library limit refuses the import', async () => {
    ensureCanImportMedia.mockResolvedValue(false)
    const {ensureInLibrary} = setup({pending: [pendingEntry('/v/new.mp4')]})
    expect(await ensureInLibrary('/v/new.mp4')).toBeNull()
    expect(api.addMedia).not.toHaveBeenCalled()
  })

  it('adds a local file, parses its path tags and moves it into the media list', async () => {
    tasks.mediaAdding.is_parsing = true
    let finishAdd!: () => void
    api.addMedia.mockReturnValue(new Promise((resolve) => { finishAdd = () => resolve({status: 200, data: {id: 12}}) }))
    api.parsePathTags.mockResolvedValue({data: [{mediaId: 12, tagId: 3}]})
    const {ensureInLibrary, ingestingPaths, media, pendingFiles, onMediaChanged} = setup({pending: [pendingEntry('/v/new.mp4')]})

    const pending = ensureInLibrary('/v/new.mp4')
    await vi.waitFor(() => expect(ingestingPaths.value.has('/v/new.mp4')).toBe(true))
    finishAdd()
    const item = await pending

    expect(api.addMedia).toHaveBeenCalledWith({path: '/v/new.mp4', type: expect.objectContaining({id: 1}), is_check_duplicates: true})
    expect(api.postTagsInMedia).toHaveBeenCalledWith([{mediaId: 12, tagId: 3}])
    expect(item).toMatchObject({id: 12})
    expect(pendingFiles.value).toEqual([])
    expect(media.value.map((row) => row.id)).toEqual([12])
    expect(onMediaChanged).toHaveBeenCalledWith(media.value)
    expect(ingestingPaths.value.size).toBe(0)
  })

  it('only drops the file from the list while showing new files only', async () => {
    api.addMedia.mockResolvedValue({status: 200, data: {id: 12}})
    const {ensureInLibrary, media, pendingFiles, onMediaChanged} = setup({pending: [pendingEntry('/v/new.mp4')], filter: 'new'})
    await ensureInLibrary('/v/new.mp4')
    expect(pendingFiles.value).toEqual([])
    expect(media.value).toEqual([])
    expect(onMediaChanged).toHaveBeenCalledTimes(1)
  })

  it('adopts the existing card when the duplicate is the same file', async () => {
    api.addMedia.mockResolvedValue({status: 202, data: {duplicate: {id: 4, path: '/v/new.mp4'}}})
    const {ensureInLibrary} = setup({pending: [pendingEntry('/v/new.mp4')]})
    expect(await ensureInLibrary('/v/new.mp4')).toMatchObject({id: 4})
    expect(setNotification).toHaveBeenCalledWith({type: 'info', title: 'folders_browser.ensure_duplicate'})
  })

  it('does not adopt a duplicate stored at another path', async () => {
    api.addMedia.mockResolvedValue({status: 202, data: {duplicate: {id: 4, path: '/other/copy.mp4'}}})
    const {ensureInLibrary, pendingFiles} = setup({pending: [pendingEntry('/v/new.mp4')]})
    expect(await ensureInLibrary('/v/new.mp4')).toBeNull()
    expect(pendingFiles.value).toHaveLength(1)
  })

  it('imports a remote file through its source', async () => {
    importRemoteFile.mockResolvedValue({id: 30})
    const {ensureInLibrary} = setup({pending: [pendingEntry('nas://conn/new.mp4')]})
    expect(await ensureInLibrary('nas://conn/new.mp4')).toMatchObject({id: 30})
    expect(api.addMedia).not.toHaveBeenCalled()
  })

  it('reports a failed add and clears the progress marker', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    api.addMedia.mockRejectedValue(new Error('disk gone'))
    const {ensureInLibrary, ingestingPaths} = setup({pending: [pendingEntry('/v/new.mp4')]})
    expect(await ensureInLibrary('/v/new.mp4')).toBeNull()
    expect(setNotification).toHaveBeenCalledWith({type: 'error', title: 'folders_browser.ensure_failed'})
    expect(ingestingPaths.value.size).toBe(0)
  })
})
