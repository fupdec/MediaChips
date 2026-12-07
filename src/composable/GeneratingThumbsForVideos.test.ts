import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createApp, nextTick, reactive} from 'vue'
import {clearVisibleItemIds, setVisibleItemIds} from '@/utils/visibleItemsWindow'
import useVideoImageGenerator from './GeneratingThumbsForVideos'
import type {MediaItem} from '@/types/stores'

const mocks = vi.hoisted(() => ({
  items: {type: 'media', itemsOnPage: [] as MediaItem[], view: 1},
  settings: {videoPreviewStatic: 'grid', videoPreviewHover: 'none'},
  checkFilesExist: vi.fn(), taskCreateGrid: vi.fn(),
  setTask: vi.fn(() => 'task'), updateTask: vi.fn(), removeTask: vi.fn(),
}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/services/typedApi', () => ({typedApi: mocks}))
vi.mock('@/stores/tasks', () => ({useTasksStore: () => mocks}))
vi.mock('@/stores/items', () => ({useItemsStore: () => mocks.items}))
vi.mock('@/stores/settings', () => ({useSettingsStore: () => mocks.settings}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({mediaPath: '/media'})}))
vi.mock('@/utils/eventBus', () => ({useEventBus: () => ({emit: vi.fn()})}))
vi.mock('@/composable/itemsListSync', () => ({useItemsListSync: () => ({getItemsFromDb: vi.fn()})}))

let unmount = () => {}
beforeEach(() => {
  vi.useFakeTimers()
  vi.clearAllMocks()
  mocks.items = reactive({type: 'media', itemsOnPage: [] as MediaItem[], view: 1})
  mocks.settings = reactive({videoPreviewStatic: 'grid', videoPreviewHover: 'none'})
})
afterEach(() => {unmount(); clearVisibleItemIds(); vi.useRealTimers()})

function setup() {
  let generator!: ReturnType<typeof useVideoImageGenerator>
  const app = createApp({setup() {
    generator = useVideoImageGenerator()
    return () => null
  }})
  app.mount(document.createElement('div'))
  unmount = () => app.unmount()
  mocks.checkFilesExist.mockImplementation(async (paths: string[]) => ({
    data: {results: Object.fromEntries(paths.map(path => [path, true]))},
  }))
  return generator
}
const videos: MediaItem[] = [{id: 1, path: '/videos/1.mp4'}, {id: 2, path: '/videos/2.mp4'}]

describe('existing storyboard checks', () => {
  it('checks known grids only once and still checks newly arriving cards', async () => {
    const generator = setup()
    await generator.createGrids(videos)
    await generator.createGrids(videos)
    expect(mocks.checkFilesExist).toHaveBeenCalledTimes(1)
    expect(mocks.taskCreateGrid).not.toHaveBeenCalled()
    await generator.createGrids([...videos, {id: 3, path: '/videos/3.mp4'}])
    expect(mocks.checkFilesExist).toHaveBeenLastCalledWith(['/media/videos/grids/3.jpg'])
  })

  it('checks again after the card window is cleared', async () => {
    const generator = setup()
    await generator.createGrids(videos)
    generator.generateImages([])
    await generator.createGrids(videos)
    expect(mocks.checkFilesExist).toHaveBeenCalledTimes(2)
  })

  it('forgets grids that have left the current generation window', async () => {
    const generator = setup()
    await generator.createGrids(videos)
    generator.generateImages([videos[0]])
    await generator.createGrids([videos[1]])
    expect(mocks.checkFilesExist).toHaveBeenCalledTimes(2)
    expect(mocks.checkFilesExist).toHaveBeenLastCalledWith(['/media/videos/grids/2.jpg'])
  })

  it('does not remember missing or inconclusive results as existing grids', async () => {
    const generator = setup()
    mocks.checkFilesExist.mockResolvedValueOnce({data: {results: {'/media/videos/grids/1.jpg': true}}})
    // Hold generation in flight so the next pass tests the existence cache alone.
    mocks.taskCreateGrid.mockImplementation(() => new Promise(() => {}))
    await generator.createGrids(videos)
    await generator.createGrids(videos)
    expect(mocks.checkFilesExist).toHaveBeenLastCalledWith(['/media/videos/grids/2.jpg'])
  })

  it('retries an existence request after a failure', async () => {
    const generator = setup()
    mocks.checkFilesExist.mockRejectedValueOnce(new Error('offline'))
    mocks.taskCreateGrid.mockImplementation(() => new Promise(() => {}))
    await generator.createGrids(videos)
    await generator.createGrids(videos)
    expect(mocks.checkFilesExist).toHaveBeenCalledTimes(2)
    expect(mocks.checkFilesExist).toHaveBeenLastCalledWith([
      '/media/videos/grids/1.jpg', '/media/videos/grids/2.jpg',
    ])
  })
})


describe('scroll-time storyboard preparation', () => {
  it('does not scan the page while scrolling and resolves only the final visible window after idle', async () => {
    setup()
    const readId = vi.fn(() => 1)
    mocks.items.itemsOnPage = [{get id() {return readId()}, path: '/videos/1.mp4'}, videos[1]]
    setVisibleItemIds([1])
    await nextTick()
    await vi.advanceTimersByTimeAsync(2500)
    expect(readId).not.toHaveBeenCalled()

    setVisibleItemIds([2])
    await nextTick()
    await vi.advanceTimersByTimeAsync(2999)
    expect(readId).not.toHaveBeenCalled()
    expect(mocks.checkFilesExist).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(1)
    expect(readId).toHaveBeenCalled()
    expect(mocks.checkFilesExist).toHaveBeenCalledExactlyOnceWith(['/media/videos/grids/2.jpg'])
  })

  it('skips page scans when storyboard previews are disabled and starts after they are enabled', async () => {
    setup()
    mocks.settings.videoPreviewStatic = 'thumb'
    const readId = vi.fn(() => 1)
    mocks.items.itemsOnPage = [{get id() {return readId()}, path: '/videos/1.mp4'}]
    setVisibleItemIds([1])
    await nextTick()
    await vi.advanceTimersByTimeAsync(4000)
    expect(readId).not.toHaveBeenCalled()
    expect(mocks.checkFilesExist).not.toHaveBeenCalled()
    mocks.settings.videoPreviewHover = 'timeline'
    await nextTick()
    await vi.advanceTimersByTimeAsync(3000)
    expect(mocks.checkFilesExist).toHaveBeenCalledExactlyOnceWith(['/media/videos/grids/1.jpg'])
  })

  it('cancels pending preparation when the page is cleared or the component unmounts', async () => {
    setup()
    mocks.items.itemsOnPage = videos
    setVisibleItemIds([1])
    await nextTick()
    mocks.items.itemsOnPage = []
    await nextTick()
    await vi.advanceTimersByTimeAsync(3000)
    expect(mocks.checkFilesExist).not.toHaveBeenCalled()
    mocks.items.itemsOnPage = videos
    await nextTick()
    unmount()
    unmount = () => {}
    await vi.advanceTimersByTimeAsync(3000)
    expect(mocks.checkFilesExist).not.toHaveBeenCalled()
  })
})
