import {createPinia, setActivePinia} from 'pinia'
import {beforeEach, expect, it, vi} from 'vitest'
import type {MediaType} from '@/types/media'

const api = vi.hoisted(() => ({updateWatchedFolder: vi.fn(), deleteWatchedFolder: vi.fn()}))
const notify = vi.hoisted(() => vi.fn())
vi.mock('@/services/typedApi', () => ({typedApi: api}))
vi.mock('@/services/notificationService', () => ({setNotification: notify}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))

import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useWatcherStore} from '@/stores/watcher'
import {useWatchedFolderActions} from './useWatchedFolderActions'

const video = {id: 1, name: 'Videos', type: 'video'} as MediaType
const image = {id: 2, name: 'Images', type: 'image'} as MediaType

beforeEach(() => {
  setActivePinia(createPinia())
  vi.clearAllMocks()
  api.updateWatchedFolder.mockResolvedValue({})
  api.deleteWatchedFolder.mockResolvedValue({})
  useAppStore().mediaTypes = [video, image]
  const watcher = useWatcherStore()
  watcher.folders = [{id: 5, path: '/Downloads', watch: true, types: [video, image]}]
  watcher.files = [{folder: {id: 5}, files: [
    {type: video, new: ['/Downloads/a.mp4'], lost: []},
    {type: image, new: ['/Downloads/a.jpg'], lost: []},
  ]}]
})

it('pauses a folder and hides its files, then brings them back', async () => {
  const {setFolderWatch} = useWatchedFolderActions()
  await setFolderWatch(5, false)
  expect(api.updateWatchedFolder).toHaveBeenCalledWith(5, {watch: false})
  expect(useWatcherStore().menuEntries).toEqual([])
  await setFolderWatch(5, true)
  expect(useWatcherStore().menuEntries).toHaveLength(1)
})

it('stops one media type but keeps the last one', async () => {
  const {setFolderType} = useWatchedFolderActions()
  await setFolderType(5, 1, false)
  expect(api.updateWatchedFolder).toHaveBeenCalledWith(5, {types: [2]})
  expect(useWatcherStore().files[0].files.map(group => group.type.id)).toEqual([2])

  await setFolderType(5, 2, false)
  expect(api.updateWatchedFolder).toHaveBeenCalledTimes(1)
  expect(notify).toHaveBeenCalledWith({type: 'info', text: 'media_inbox.one_type_required'})
})

it('removes the last folder with its reports only after confirmation', async () => {
  const {removeFolder} = useWatchedFolderActions()
  removeFolder(5, 'Downloads')
  expect(api.deleteWatchedFolder).not.toHaveBeenCalled()
  await useDialogsStore().confirm.action?.()
  expect(api.deleteWatchedFolder).toHaveBeenCalledWith(5)
  expect(useWatcherStore().folders).toEqual([])
  expect(useWatcherStore().menuEntries).toEqual([])
})

it('leaves the folder as it was when the server refuses', async () => {
  api.updateWatchedFolder.mockRejectedValue(new Error('offline'))
  vi.spyOn(console, 'error').mockImplementation(() => {})
  await useWatchedFolderActions().setFolderWatch(5, false)
  expect(useWatcherStore().folders[0].watch).toBe(true)
  expect(notify).toHaveBeenCalledWith({type: 'error', text: 'notifications_text.folder_toggle_failed'})
})
