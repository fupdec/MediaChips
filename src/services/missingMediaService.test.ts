import {beforeEach, describe, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {missingMediaApi, notifyMissingMedia, onMissingMediaRestored} from './missingMediaService'
import {useNotificationsStore} from '@/stores/notifications'
import {useDialogsStore} from '@/stores/dialogs'
import type {MissingMediaStatus} from '@shared/fileAvailability'

const sync = vi.hoisted(() => ({getItemsFromDb: vi.fn(), removeEntitiesFromState: vi.fn()}))
vi.mock('@/composable/itemsListSync', () => ({useItemsListSync: () => sync}))
vi.mock('@/services/lazyTranslate', () => ({
  translateLazy: async (key: string) => key,
}))
vi.mock('@/services/desktopChrome', () => ({
  maybeShowOsNotification: vi.fn(),
  scheduleDesktopChromeSync: vi.fn(),
}))

type Action = {id: string; action: () => void}
const actions = (index = 0) => useNotificationsStore().notifications[index]!.actions as Action[]

const media = {id: 7, path: '/Volumes/External/movie.mp4'}
const trashed = {id: 7, path: media.path, deletedAt: '2026-12-28T00:00:00.000Z'}
let status: MissingMediaStatus

beforeEach(() => {
  setActivePinia(createPinia())
  vi.restoreAllMocks()
  sync.getItemsFromDb.mockClear()
  sync.removeEntitiesFromState.mockClear()
  status = {library: 'lib', id: media.id, path: media.path, state: 'missing'}
  vi.spyOn(missingMediaApi, 'status').mockImplementation(async () => ({...status}))
  vi.spyOn(missingMediaApi, 'trash').mockResolvedValue({trashed: [trashed], skipped: []})
  vi.spyOn(missingMediaApi, 'restore').mockResolvedValue({restoredIds: [7]})
})

describe('missing media notifications', () => {
  it('opens the relink dialog for the same card', async () => {
    await notifyMissingMedia(media)
    const notifications = useNotificationsStore()
    expect(notifications.notifications[0]).toMatchObject({title: 'notifications_text.file_not_found', text: media.path})
    expect(actions().map(action => action.id)).toEqual(['locate', 'remove'])

    actions()[0]!.action()
    await vi.waitFor(() => expect(useDialogsStore().mediaCardAction.kind).toBe('relink'))
    expect(useDialogsStore().mediaCardAction.media).toMatchObject(media)
    useDialogsStore().mediaCardAction.onRelinked?.()
    expect(notifications.notifications).toHaveLength(0)
  })

  it('moves the card to Trash and restores it from the resulting notification', async () => {
    await notifyMissingMedia(media)
    const restored = vi.fn()
    const unsubscribe = onMissingMediaRestored(restored)
    actions()[1]!.action()
    const notifications = useNotificationsStore()
    await vi.waitFor(() => expect(notifications.notifications[0]?.title).toBe('missingMedia.trashed'))
    expect(missingMediaApi.trash).toHaveBeenCalledWith({
      library: 'lib', items: [media], confirmedDrives: [],
    })
    expect(sync.removeEntitiesFromState).toHaveBeenCalledWith({ids: [7], type: 'media'})

    actions()[0]!.action()
    await vi.waitFor(() => expect(restored).toHaveBeenCalledWith('lib', [7]))
    expect(missingMediaApi.restore).toHaveBeenCalledWith({library: 'lib', items: [trashed]})
    expect(sync.getItemsFromDb).toHaveBeenCalledWith({type: 'media'})
    unsubscribe()
  })

  it('warns about a disconnected drive and asks before removing its card', async () => {
    status.disconnectedDrive = '/Volumes/External'
    await notifyMissingMedia(media)
    const notifications = useNotificationsStore()
    expect(notifications.notifications[0]).toMatchObject({type: 'warning', title: 'missingMedia.driveDisconnected'})

    actions()[1]!.action()
    const dialogs = useDialogsStore()
    await vi.waitFor(() => expect(dialogs.confirm.show).toBe(true))
    expect(dialogs.confirm.notice).toContain('/Volumes/External')
    expect(missingMediaApi.trash).not.toHaveBeenCalled()

    dialogs.confirm.show = false
    await new Promise(resolve => setTimeout(resolve, 0))
    expect(missingMediaApi.trash).not.toHaveBeenCalled()

    actions()[1]!.action()
    await vi.waitFor(() => expect(dialogs.confirm.show).toBe(true))
    await dialogs.confirm.action?.()
    await vi.waitFor(() => expect(missingMediaApi.trash).toHaveBeenCalledWith({
      library: 'lib', items: [media], confirmedDrives: ['/Volumes/External'],
    }))
  })

  it('does not act on a card that changed after the notification', async () => {
    await notifyMissingMedia(media)
    status = {...status, state: 'changed'}
    actions()[1]!.action()
    await vi.waitFor(() => expect(useNotificationsStore().notifications[0]?.title).toBe('missingMedia.changed'))
    expect(missingMediaApi.trash).not.toHaveBeenCalled()
  })

  it('keeps a plain notification when the card status cannot be loaded', async () => {
    vi.mocked(missingMediaApi.status).mockRejectedValue(new Error('offline'))
    await notifyMissingMedia(media)
    expect(useNotificationsStore().notifications[0]).toMatchObject({title: 'notifications_text.file_not_found'})
    expect(useNotificationsStore().notifications[0]?.actions).toBeUndefined()
  })
})
