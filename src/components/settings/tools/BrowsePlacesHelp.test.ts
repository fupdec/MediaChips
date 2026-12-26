import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createApp, nextTick, type App} from 'vue'
import BrowsePlacesHelp from './BrowsePlacesHelp.vue'
import {typedApi} from '@/services/typedApi'

vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string, params?: {places?: string}) => [key, params?.places].filter(Boolean).join(' ')})}))
vi.mock('@/services/typedApi', () => ({typedApi: {listBrowsePlaces: vi.fn()}}))

let app: App, host: HTMLDivElement
const open = async () => {
  const details = host.querySelector('details')!
  details.open = true
  details.dispatchEvent(new Event('toggle'))
  await new Promise(resolve => setTimeout(resolve, 0))
  await nextTick()
}
beforeEach(() => {
  vi.resetAllMocks()
  host = document.createElement('div')
  document.body.append(host)
  app = createApp(BrowsePlacesHelp)
  app.mount(host)
})
afterEach(() => { app.unmount(); host.remove() })

it('lists the mounted folders of a container only after it is opened', async () => {
  vi.mocked(typedApi.listBrowsePlaces).mockResolvedValue({data: {
    container: true, places: [{id: 'a', path: '/media/video', name: 'video', icon: ''}],
  }} as never)
  expect(typedApi.listBrowsePlaces).not.toHaveBeenCalled()
  await open()
  expect(host.textContent).toContain('browse_places_list /media/video')
  expect(host.textContent).toContain('browse_places_docker')
})

it('does not claim there are no places when loading fails', async () => {
  vi.spyOn(console, 'warn').mockImplementation(() => {})
  vi.mocked(typedApi.listBrowsePlaces).mockRejectedValue(new Error('offline'))
  await open()
  expect(host.textContent).toContain('browse_places_explain')
  expect(host.textContent).not.toContain('roots_empty_title')
})
