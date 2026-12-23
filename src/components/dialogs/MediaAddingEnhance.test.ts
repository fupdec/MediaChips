import {afterEach, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, reactive} from 'vue'
import MediaAddingEnhance from './MediaAddingEnhance.vue'
import {defaultEnhanceSelection, type EnhanceSelection, type EnhanceStep} from '@/utils/mediaAddingEnhance'

vi.mock('vue-i18n', () => ({useI18n: () => ({
  t: (key: string, values?: {size?: number}) => key.replace('media.adding.make_library_smart_', '') + (values?.size ? `:${values.size}` : ''),
})}))
vi.mock('vuetify/lib/components/VBtn/index.mjs', async () => {
  const {h: create} = await vi.importActual<typeof import('vue')>('vue')
  return {VBtn: {props: ['disabled'], render(this: {disabled: boolean, $slots: {default: () => never}}) {
    return create('button', {disabled: this.disabled}, this.$slots.default())
  }}}
})
vi.mock('vuetify/lib/components/VCard/index.mjs', async () => {
  const {h: create} = await vi.importActual<typeof import('vue')>('vue')
  return {VCard: {render(this: {$slots: {default: () => never}}) { return create('div', this.$slots.default()) }}}
})
vi.mock('vuetify/lib/components/VProgressLinear/index.mjs', () => ({VProgressLinear: {render: () => null}}))
vi.mock('./MediaAddingEnhanceOption.vue', async () => {
  const {h: create} = await vi.importActual<typeof import('vue')>('vue')
  return {default: {props: ['label', 'note', 'disabled'], render(this: {label: string, note: string, disabled: boolean}) {
    return create('i', `${this.label}|${this.note}|${this.disabled ? 'off' : 'on'}`)
  }}}
})

let app: ReturnType<typeof createApp>
const run = vi.fn()
const stop = vi.fn()

function mount(values: Record<string, unknown> = {}) {
  const state = reactive({
    selection: defaultEnhanceSelection() as EnhanceSelection,
    steps: ['pathTags', 'grids', 'faces', 'clip'] as EnhanceStep[],
    downloads: {}, peopleCategory: true, running: false, blocked: false, progress: 0, status: '', summary: [] as string[],
    ...values,
  })
  app = createApp({render: () => h(MediaAddingEnhance, {...state, onRun: run, onStop: stop})})
  app.mount(document.body.appendChild(document.createElement('div')))
  return state
}
const button = (text: string) => [...document.querySelectorAll('button')].find((item) => item.textContent?.includes(text))
const options = () => [...document.querySelectorAll('i')].map((item) => item.textContent)

afterEach(() => {
  app.unmount()
  document.body.innerHTML = ''
  vi.clearAllMocks()
})

it('says what the button does and keeps the choice out of the way', async () => {
  mount()
  expect(document.body.textContent).toContain('path_tags · grids · clip')
  expect(options()).toEqual([])
  button('start')!.click()
  expect(run).toHaveBeenCalledOnce()
})

it('explains downloads and unavailable options in the list', async () => {
  mount({
    selection: {...defaultEnhanceSelection(), faces: true}, downloads: {faces: 186}, peopleCategory: false,
  })
  button('configure')!.click()
  await nextTick()
  expect(options()).toEqual([
    'path_tags||on', 'grids||on', 'faces|download:186|on', 'blind_faces|blind_faces_need_category|off', 'clip||on',
  ])
})

it('cannot start with nothing selected and has nothing to configure for a single step', () => {
  mount({steps: ['pathTags'], selection: {...defaultEnhanceSelection(), pathTags: false}})
  expect(document.body.textContent).toContain('nothing')
  expect(button('start')!.disabled).toBe(true)
  expect(button('configure')).toBeUndefined()
})

it('offers only stopping while running', () => {
  mount({running: true, status: 'Working'})
  expect(document.body.textContent).toContain('Working')
  expect(button('start')).toBeUndefined()
  button('common.stop')!.click()
  expect(stop).toHaveBeenCalledOnce()
})
