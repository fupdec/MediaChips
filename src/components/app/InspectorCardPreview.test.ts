import {afterEach, expect, it, vi} from 'vitest'
import {createApp, h, type App} from 'vue'
import InspectorCardPreview from './InspectorCardPreview.vue'

vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({
  VIcon: {setup: (_: unknown, {slots}: any) => () => h('i', slots.default?.())},
}))

let app: App | null = null
let host: HTMLDivElement

function mount(props: Record<string, unknown>) {
  host = document.createElement('div')
  document.body.append(host)
  app = createApp(InspectorCardPreview, props)
  app.mount(host)
  return host
}

afterEach(() => {
  app?.unmount()
  app = null
  host?.remove()
})

it('letterboxes a video thumb unless the card crop is cover', () => {
  const root = mount({src: '/thumb/1.jpg', kind: 'video', fit: 'contain'})
  const img = root.querySelector('img.thumb')
  expect(img?.getAttribute('src')).toBe('/thumb/1.jpg')
  expect(img?.classList.contains('thumb--cover')).toBe(false)
})

it('crops a near-16:9 video like the card', () => {
  const root = mount({src: '/thumb/1.jpg', kind: 'video', fit: 'cover'})
  expect(root.querySelector('img.thumb--cover')).toBeTruthy()
})

it('uses the card image crop classes', () => {
  const contain = mount({src: '/thumb/2.jpg', kind: 'image', fit: 'contain'})
  expect(contain.querySelector('img.thumb-img--contain')).toBeTruthy()
  app?.unmount()
  host.remove()

  const cover = mount({src: '/thumb/2.jpg', kind: 'image', fit: 'cover'})
  expect(cover.querySelector('img.thumb-img--cover')).toBeTruthy()
})

it('shows the card placeholder when a picture is missing', () => {
  const root = mount({kind: 'video', fit: 'contain', path: '/clip.mp4'})
  expect(root.querySelector('.media-thumb-placeholder')).toBeTruthy()
  expect(root.querySelector('img')).toBeFalsy()
})

it('shows tag initials on the card tile when a tag has no picture', () => {
  const root = mount({kind: 'tag', fit: 'cover', initials: 'WL'})
  expect(root.querySelector('.tag-thumb-placeholder__initials')?.textContent).toBe('WL')
})
