import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import useItemContextMenu from './ItemContextMenu'
import type {ItemContextMenuEntry} from '@/types/itemsPage'
import type {MediaItem} from '@/types/stores'

const mocks = vi.hoisted(() => ({
  items: {} as any,
  app: {} as any,
  adult: false,
  copy: vi.fn(),
  exists: vi.fn(),
  basics: vi.fn(),
  notify: vi.fn(),
  setTask: vi.fn(() => 1),
  updateTask: vi.fn(),
  operations: {moving: {active: false}} as any,
}))
vi.mock('@/stores/items', () => ({useItemsStore: () => mocks.items}))
vi.mock('@/stores/app', () => ({useAppStore: () => mocks.app}))
vi.mock('@/stores/dialogs', () => ({useDialogsStore: () => ({})}))
vi.mock('@/stores/settings', () => ({useSettingsStore: () => ({locale: 'en'})}))
vi.mock('@/stores/notifications', () => ({useNotificationsStore: () => ({})}))
vi.mock('@/stores/operations', () => ({useOperationsStore: () => mocks.operations}))
vi.mock('@/utils/copyToClipboard', () => ({copyToClipboard: mocks.copy}))
vi.mock('@/services/fileService', () => ({checkFileExists: mocks.exists}))
vi.mock('@/services/notificationService', () => ({setNotification: mocks.notify}))
vi.mock('@/stores/tasks', () => ({useTasksStore: () => ({heavyConflict: () => null, setTask: mocks.setTask, updateTask: mocks.updateTask})}))
vi.mock('@/stores/sessionFocus', () => ({useSessionFocusStore: () => ({isActive: false, tags: []})}))
vi.mock('@/utils/eventBus', () => ({useEventBus: () => ({emit: vi.fn()})}))
vi.mock('@/composable/itemsListSync', () => ({useItemsListSync: () => ({})}))
vi.mock('@/composable/appCatalogs', () => ({reloadTagsCatalog: vi.fn(), reloadTabsCatalog: vi.fn()}))
vi.mock('@/composable/useMoveTagsToCategory', () => ({useMoveTagsToCategory: () => ({})}))
vi.mock('@/utils/openMediaList', () => ({useOpenMediaList: () => ({})}))
vi.mock('@/composable/useSessionFocusActions', () => ({useSessionFocusActions: () => ({})}))
vi.mock('@/composable/useAppPlatform', () => ({detectAppPlatform: () => ({isMac: false})}))
vi.mock('@/services/adultFeatures', () => ({isAdultUiAvailable: () => mocks.adult}))
vi.mock('@mediachips/plugin-adult/stores/scraper', () => ({useScraperStore: () => ({})}))
vi.mock('@mediachips/plugin-adult/stores/sceneScraper', () => ({useSceneScraperStore: () => ({autoScrapeInProgress: false})}))
vi.mock('@mediachips/plugin-adult/composables/useAutoScrapeBatch', () => ({useAutoScrapeBatch: () => ({})}))
vi.mock('@mediachips/plugin-adult/composables/useAutoSceneScrapeBatch', () => ({useAutoSceneScrapeBatch: () => ({})}))
vi.mock('@mediachips/plugin-tmdb/composables/useTmdbPersonAutoScrapeBatch', () => ({useTmdbPersonAutoScrapeBatch: () => ({})}))
vi.mock('@/services/typedApi', () => ({typedApi: {getMediaBasics: mocks.basics}}))

const MEDIA_TYPES = {video: 1, image: 2, audio: 3, text: 4} as const

beforeEach(() => {
  vi.clearAllMocks()
  mocks.operations = {moving: {active: false}}
  mocks.exists.mockResolvedValue(true)
  mocks.basics.mockResolvedValue({data: {items: []}})
  mocks.adult = false
  mocks.app = {
    tags: [],
    playlists: [],
    mediaTypes: Object.entries(MEDIA_TYPES).map(([type, id]) => ({id, type, name: type})),
  }
  mocks.items = {isSelect: false, selection: [], entities: [], environment: {}}
})

const media = (kind: keyof typeof MEDIA_TYPES, path = `/library/file.${kind}`) =>
  ({id: 1, name: 'file', path, mediaTypeId: MEDIA_TYPES[kind]}) as unknown as MediaItem

/** Names with `|` for dividers and `[...]` for submenus, so the order of groups is readable in the assertions. */
const outline = (entries: ItemContextMenuEntry[]): string[] => entries.map(entry => {
  if (entry.type === 'divider') return '|'
  if (entry.type === 'menu') return `${entry.name} [${outline(entry.menu ?? []).join(', ')}]`
  return String(entry.name)
})

const menuFor = (item: MediaItem, options: {select?: number[]; appBar?: boolean; missing?: boolean} = {}) => {
  if (options.select) {
    mocks.items.isSelect = true
    mocks.items.selection = options.select
  }
  return useItemContextMenu(item, 'media', null, !options.missing, null, options.appBar ? {selectionControls: false} : {})
    .getContextMenu()
}

const hasStrayDividers = (entries: ItemContextMenuEntry[]): boolean =>
  entries[0]?.type === 'divider'
  || entries[entries.length - 1]?.type === 'divider'
  || entries.some((entry, index) => entry.type === 'divider' && entries[index + 1]?.type === 'divider')
  || entries.some(entry => entry.menu && hasStrayDividers(entry.menu))

describe('media context menu structure', () => {
  it('keeps frequent actions at the top level of a single video card', () => {
    expect(outline(menuFor(media('video')))).toEqual([
      'Play',
      'Open with [External Player, mpv]',
      '|',
      'Edit',
      'Add to playlist [Create playlist]',
      'Auto-fill [Parse Tags in path, Apply tags from similar, Detect faces, Generate chapters]',
      'Metadata [Change history and undo, Import and export metadata]',
      '|',
      'Find similar [Visually similar, Similar by meaning, Playlist of similar]',
      'Find duplicates',
      '|',
      'Copy [Card title, File name, Full path]',
      "Open file's folder",
      'Move file to...',
      'File operations [Organize into folders by tags…, File copies, Detach all copies, Manage originals, Locate original file, Update File Info, |, Convert video…, AI upscale…]',
      '|',
      'Select',
      '|',
      'Delete',
    ])
  })

  it('keeps the same groups for a selection, without single-card entries', () => {
    expect(outline(menuFor(media('video'), {select: [1, 2]}))).toEqual([
      'Bulk Edit',
      'Add to playlist [Create playlist]',
      'Auto-fill [Parse Tags in path, Apply tags from similar, Detect faces, Generate chapters]',
      'Import and export metadata',
      '|',
      'Find duplicates',
      'Merge media…',
      '|',
      'Copy [Card titles, File names, Full paths]',
      'Move files to…',
      'File operations [Organize into folders by tags…, Detach all copies, Manage originals, Update File Info, |, Convert video…, AI upscale…]',
      '|',
      'Unselect',
      '|',
      'Delete',
    ])
  })

  it('keeps single-card actions when exactly that card is selected', () => {
    const names = outline(menuFor(media('video'), {select: [1]}))
    expect(names).toContain('Play')
    expect(names).toContain("Open file's folder")
    expect(names.some(name => name.startsWith('Find similar'))).toBe(true)
    expect(names).not.toContain('Merge media…')
  })

  it('does not duplicate the locate command for a missing file', () => {
    const names = outline(menuFor(media('video'), {missing: true})).join(', ')
    expect(names.match(/Locate original file/g)).toHaveLength(1)
  })

  describe('image menu on a phone', () => {
    const width = window.innerWidth
    beforeEach(() => { window.innerWidth = 390 })
    afterEach(() => { window.innerWidth = width })

    it('groups everything but opening, editing, selecting and deleting', () => {
      expect(outline(menuFor(media('image')))).toEqual([
        'View image',
        'Edit',
        '|',
        'Add to… [Add to gallery…, Add to photos of a tag…]',
        'Tags and metadata [Parse Tags in path, Change history and undo, Import and export metadata]',
        'Similar and duplicates [Similar by meaning, Find duplicates]',
        "File [Open image file, Copy [Card title, File name, Full path], Open file's folder, Move file to..., File operations [Organize into folders by tags…, File copies, Detach all copies, Manage originals, Locate original file, Update File Info]]",
        '|',
        'Select',
        '|',
        'Delete',
      ])
    })

    it('keeps bulk actions of a selection', () => {
      const names = outline(menuFor(media('image'), {select: [1, 2]}))
      expect(names[0]).toBe('Bulk Edit')
      expect(names).toContain('Similar and duplicates [Find duplicates, Merge media…]')
    })

    it('offers to locate a missing image first', () => {
      expect(outline(menuFor(media('image'), {missing: true}))[0]).toBe('Locate original file')
    })

    it('leaves the video menu as it is', () => {
      expect(outline(menuFor(media('video')))).toContain('Find duplicates')
    })
  })

  it('flattens the single similar-image action', () => {
    const names = outline(menuFor(media('image')))
    expect(names).toContain('Similar by meaning')
    expect(names.some(name => name.startsWith('Find similar ['))).toBe(false)
  })

  it('copies selected values in selection order, including unloaded cards', async () => {
    const first = {...media('video', '/library/original.mp4'), name: 'Card title'}
    mocks.items.entities = [first]
    mocks.basics.mockResolvedValue({data: {items: [{id: 2, name: 'Other title', path: '/other/second.mp4'}]}})
    const menu = menuFor(first, {select: [2, 1]})
    const copy = menu.find(entry => entry.name === 'Copy')!
    await copy.menu![0].action!()
    expect(mocks.copy).toHaveBeenLastCalledWith('Other title\nCard title', expect.any(Object))
    await copy.menu![1].action!()
    expect(mocks.copy).toHaveBeenLastCalledWith('second.mp4\noriginal.mp4', expect.any(Object))
    await copy.menu![2].action!()
    expect(mocks.copy).toHaveBeenLastCalledWith('/other/second.mp4\n/library/original.mp4', expect.any(Object))
  })

  it('keeps bulk availability independent of the anchor and skips missing originals', async () => {
    const first = media('video')
    mocks.items.entities = [first, {...first, id: 2, path: '/missing.mp4'}]
    mocks.exists.mockImplementation(async (path: string) => path !== '/missing.mp4')
    const available = menuFor(first, {select: [1, 2]})
    const missing = menuFor(first, {select: [1, 2], missing: true})
    expect(outline(missing)).toEqual(outline(available))
    const move = missing.find(entry => entry.name === 'Move files to…')!
    expect(move.disabled).toBe(false)
    await move.action!()
    expect(mocks.operations.moving.ids).toEqual([1])
    expect(mocks.operations.moving.dialog).toBe(true)
    expect(mocks.notify).toHaveBeenCalledWith(expect.objectContaining({text: expect.stringContaining('1 of 2')}))
  })

  it.each([
    ['C:\\media\\to-be-sorted\\video.mp4', 'C:\\media\\to-be-sorted'],
    ['C:\\video.mp4', 'C:\\'],
    ['\\\\server\\media\\to-be-sorted\\video.mp4', '\\\\server\\media\\to-be-sorted'],
    ['/media/to-be-sorted/video.mp4', '/media/to-be-sorted'],
  ])('starts moving %s in its current folder', async (source, folder) => {
    mocks.operations.moving.folderPath = '/previous/destination'
    const menu = menuFor(media('video', source))
    await menu.find(entry => entry.name === 'Move file to...')!.action!()
    expect(mocks.operations.moving.folderPath).toBe(folder)
    expect(mocks.operations.moving.dialog).toBe(true)
  })

  it('does not open a move dialog when no selected originals are available', async () => {
    mocks.items.entities = [media('video'), {...media('video'), id: 2}]
    mocks.exists.mockResolvedValue(false)
    const menu = menuFor(media('video'), {select: [1, 2]})
    await menu.find(entry => entry.name === 'Move files to…')!.action!()
    expect(mocks.operations.moving.dialog).toBeUndefined()
    expect(mocks.notify).toHaveBeenCalledWith(expect.objectContaining({text: expect.stringContaining('0 of 2')}))
  })

  it('disables path copying without a stored path', () => {
    const menu = menuFor(media('video', ''), {missing: true})
    const copy = menu.find(entry => entry.name === 'Copy')!
    expect(copy.menu![0].disabled).toBe(false)
    expect(copy.menu![1].disabled).toBe(true)
    expect(copy.menu![2].disabled).toBe(true)
  })

  it('cancels checking a selection before opening the move dialog', async () => {
    mocks.items.entities = [media('video'), {...media('video'), id: 2}]
    mocks.setTask.mockImplementationOnce((task: any) => { task.action(); return 1 })
    const menu = menuFor(media('video'), {select: [1, 2]})
    await menu.find(entry => entry.name === 'Move files to…')!.action!()
    expect(mocks.exists).not.toHaveBeenCalled()
    expect(mocks.operations.moving.dialog).toBeUndefined()
    expect(mocks.updateTask).toHaveBeenLastCalledWith(1, {done: true, action: undefined})
  })

  it('shows the app bar selection menu without the select toggle', () => {
    const card = outline(menuFor(media('video'), {select: [1, 2]}))
    const appBar = outline(menuFor(media('video'), {select: [1, 2], appBar: true}))
    expect(appBar).toEqual([...card.slice(0, -4), '|', 'Delete'])
  })

  it('offers to locate a missing file instead of disabled open entries', () => {
    const names = outline(menuFor(media('video'), {missing: true}))
    expect(names.slice(0, 2)).toEqual(['Locate original file', '|'])
    expect(names).not.toContain('Play')
  })

  it('puts scene scraping into Auto-fill for one card and for a selection', () => {
    mocks.adult = true
    const autoTag = (names: string[]) => names.find(name => name.startsWith('Auto-fill'))
    expect(autoTag(outline(menuFor(media('video'))))).toMatch(/Generate chapters, TPDB auto scrape scene\]$/)
    expect(autoTag(outline(menuFor(media('video'), {select: [1, 2]})))).toMatch(/Generate chapters, TPDB auto scrape scenes\]$/)
  })

  it.each(['video', 'image', 'audio', 'text'] as const)('has no stray dividers for a %s card or selection', (kind) => {
    expect(hasStrayDividers(menuFor(media(kind)))).toBe(false)
    expect(hasStrayDividers(menuFor(media(kind), {select: [1, 2]}))).toBe(false)
    expect(hasStrayDividers(menuFor(media(kind), {select: []}))).toBe(false)
  })

  it('opens other media types first and keeps video-only submenus away', () => {
    const audio = outline(menuFor(media('audio')))
    expect(audio.slice(0, 2)).toEqual(['Play', 'External Player'])
    const image = outline(menuFor(media('image')))
    expect(image.slice(0, 2)).toEqual(['View image', 'Open image file'])
    expect(image.slice(2, 4)).toEqual(['|', 'Edit'])
    expect(image).toContain('Add to gallery…')
    expect(image.some(name => name.includes('Convert video'))).toBe(false)
    expect(outline(menuFor(media('text', '/library/notes.txt')))[0]).toMatch(/text/i)
  })
})
