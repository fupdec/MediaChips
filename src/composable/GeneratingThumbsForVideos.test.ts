import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createApp} from 'vue'
import useVideoImageGenerator from './GeneratingThumbsForVideos'
import type {MediaItem} from '@/types/stores'

const mocks = vi.hoisted(() => ({
  checkFilesExist: vi.fn(), taskCreateGrid: vi.fn(),
  setTask: vi.fn(() => 'task'), updateTask: vi.fn(), removeTask: vi.fn(),
}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/services/typedApi', () => ({typedApi: mocks}))
vi.mock('@/stores/tasks', () => ({useTasksStore: () => mocks}))
vi.mock('@/stores/items', () => ({useItemsStore: () => ({type: 'media', itemsOnPage: [], view: 1})}))
vi.mock('@/stores/settings', () => ({useSettingsStore: () => ({videoPreviewStatic: 'grid'})}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({mediaPath: '/media'})}))
vi.mock('@/utils/eventBus', () => ({useEventBus: () => ({emit: vi.fn()})}))
vi.mock('@/composable/itemsListSync', () => ({useItemsListSync: () => ({getItemsFromDb: vi.fn()})}))

let unmount = () => {}
beforeEach(() => {vi.useFakeTimers(); vi.clearAllMocks()})
afterEach(() => {unmount(); vi.useRealTimers()})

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
