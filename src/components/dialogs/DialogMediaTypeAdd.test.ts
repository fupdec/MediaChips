import {createApp, h, nextTick} from 'vue'
import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import DialogMediaTypeAdd from './DialogMediaTypeAdd.vue'

const mocks = vi.hoisted(() => ({pickIcon: (_icon: string) => {}}))
const slotOnly = vi.hoisted(() => async (...names: string[]) => {
  const {h: create} = await vi.importActual<typeof import('vue')>('vue')
  return Object.fromEntries(names.map(name => [name, {
    render(this: {$slots: {default?: () => never}}) { return create('div', this.$slots.default?.()) },
  }]))
})
vi.mock('vuetify/lib/components/VAlert/index.mjs', () => slotOnly('VAlert'))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => slotOnly('VBtn'))
vi.mock('vuetify/lib/components/VChip/index.mjs', () => slotOnly('VChip'))
vi.mock('vuetify/lib/components/VForm/index.mjs', () => slotOnly('VForm'))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => slotOnly('VIcon'))
vi.mock('vuetify/lib/components/VInput/index.mjs', () => slotOnly('VInput'))
vi.mock('vuetify/lib/components/VList/index.mjs', () => slotOnly('VListItem'))
vi.mock('vuetify/lib/components/VTextField/index.mjs', () => slotOnly('VTextField'))
vi.mock('vuetify/lib/components/VCombobox/index.mjs', () => ({VCombobox: {
  props: ['modelValue'],
  render(this: {modelValue: string[]}) { return h('output', this.modelValue.join(',')) },
}}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/services/typedApi', () => ({typedApi: {}}))
vi.mock('@/services/requestErrorNotice', () => ({notifyRequestError: vi.fn()}))
vi.mock('@/components/elements/AppDialog.vue', () => slotOnly('default'))
vi.mock('@/components/dialogs/DialogIcons.vue', () => ({__esModule: true, default: {
  emits: ['apply'],
  setup(_props: object, {emit}: {emit: (event: string, icon: string) => void}) {
    mocks.pickIcon = icon => emit('apply', icon)
    return () => null
  },
}}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({mediaTypes: [
  {id: 1, type: 'video', custom: false, extensions: 'mp4,mkv'},
  {id: 2, type: 'text', custom: false, extensions: 'txt'},
]})}))

let host: HTMLElement
let app: ReturnType<typeof createApp>
beforeEach(() => {
  host = document.createElement('div')
  app = createApp(() => h(DialogMediaTypeAdd, {dialog: true}))
  app.mount(host)
})
afterEach(() => app.unmount())

const kinds = () => Array.from(host.querySelectorAll<HTMLButtonElement>('[role="radio"]'))
const suggestions = () => Array.from(host.querySelectorAll<HTMLButtonElement>('.media-type-add__suggestion'))
const icon = () => host.querySelector('.icon-name-row')!.textContent

it('suggests the extensions of the chosen kind and moves them to the field', async () => {
  expect(suggestions()).toHaveLength(0)
  kinds()[0].click()
  await nextTick()
  expect(kinds()[0].getAttribute('aria-checked')).toBe('true')
  expect(suggestions().map(item => item.textContent?.trim())).toEqual(['mp4', 'mkv'])

  suggestions()[1].click()
  await nextTick()
  expect(host.querySelector('output')!.textContent).toBe('mkv')
  host.querySelector<HTMLButtonElement>('.media-type-add__all')!.click()
  await nextTick()
  expect(host.querySelector('output')!.textContent).toBe('mkv,mp4')
  expect(suggestions()).toHaveLength(0)
})

it('moves the choice with arrow keys', async () => {
  kinds()[0].dispatchEvent(new KeyboardEvent('keydown', {key: 'ArrowLeft', bubbles: true}))
  await nextTick()
  expect(kinds().map(item => item.getAttribute('aria-checked')).indexOf('true')).toBe(kinds().length - 1)
})

it('changes the icon with the kind until one is picked', async () => {
  expect(icon()).toContain('mdi-shape')
  kinds()[0].click()
  await nextTick()
  expect(icon()).toContain('mdi-video-outline')
  await vi.dynamicImportSettled()
  await nextTick()
  mocks.pickIcon('star')
  kinds()[1].click()
  await nextTick()
  expect(icon()).toContain('mdi-star')
})
