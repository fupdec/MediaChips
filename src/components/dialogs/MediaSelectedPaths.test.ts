import {afterEach, expect, it, vi} from 'vitest'
import {createApp, h} from 'vue'
import MediaSelectedPaths from './MediaSelectedPaths.vue'

vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string, values?: {path?: string}) => values?.path ?? key})}))
vi.mock('vuetify/lib/components/VBtn/index.mjs', async () => {
  const {h: create} = await vi.importActual<typeof import('vue')>('vue')
  return {VBtn: {render: () => create('button')}}
})
vi.mock('vuetify/lib/components/VVirtualScroll/index.mjs', async () => {
  const {h: create} = await vi.importActual<typeof import('vue')>('vue')
  return {VVirtualScroll: {props: ['items'], render(this: {items: string[], $slots: {default: (props: object) => never}}) {
    return create('div', this.items.map((item) => this.$slots.default({item})))
  }}}
})

afterEach(() => { document.body.innerHTML = '' })

it('shows readable names and removes the entry by its real path', () => {
  const remove = vi.fn()
  const app = createApp({render: () => h(MediaSelectedPaths, {
    paths: ['gdrive://1', '/video/b.mp4'], titles: {'gdrive://1': 'Movies/a.mp4'}, onRemove: remove,
  })})
  app.mount(document.body.appendChild(document.createElement('div')))
  expect([...document.querySelectorAll('bdi')].map((item) => item.textContent)).toEqual(['Movies/a.mp4', '/video/b.mp4'])
  const buttons = document.querySelectorAll('button')
  expect(buttons[0].getAttribute('aria-label')).toBe('Movies/a.mp4')
  buttons[0].click()
  expect(remove).toHaveBeenCalledWith('gdrive://1')
  app.unmount()
})
