import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createApp, defineComponent, h, nextTick, ref} from 'vue'
import type {SavedFilter} from '@/types/stores'
import DialogFilterRename from './DialogFilterRename.vue'

const api = vi.hoisted(() => ({updateSavedFilter: vi.fn()}))
const notifyRequestError = vi.hoisted(() => vi.fn())
const getSavedFilters = vi.hoisted(() => vi.fn())
const frame = vi.hoisted(() => ({
  props: {} as {modelValue: boolean, buttons: {action: () => Promise<void>}[], guard: {dirty: {value: boolean}}},
}))

vi.mock('@/services/typedApi', () => ({typedApi: api}))
vi.mock('@/services/requestErrorNotice', () => ({notifyRequestError}))
vi.mock('@/services/filterService', () => ({getSavedFilters}))
vi.mock('@/components/dialogs/DialogIcons.vue', () => ({__esModule: true, default: {render: () => null}}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/components/elements/AppDialog.vue', async () => {
  const {defineComponent: define} = await vi.importActual<typeof import('vue')>('vue')
  return {
    default: define({
      props: ['modelValue', 'title', 'icon', 'buttons', 'guard'],
      setup: (props, {slots}) => () => {
        frame.props = {...props} as unknown as typeof frame.props
        return slots.default?.()
      },
    }),
  }
})
vi.mock('vuetify/lib/components/VForm/index.mjs', async () => {
  const vue = await vi.importActual<typeof import('vue')>('vue')
  return {
    VForm: vue.defineComponent({
      setup(_props, {slots, expose}) {
        expose({validate: async () => ({valid: true})})
        return () => vue.h('form', slots.default?.())
      },
    }),
  }
})
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: {render: () => null}}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: {render: () => null}}))
vi.mock('vuetify/lib/components/VTextField/index.mjs', async () => {
  const vue = await vi.importActual<typeof import('vue')>('vue')
  return {
    VTextField: vue.defineComponent({
      props: ['modelValue'],
      emits: ['update:modelValue'],
      setup: (props, {emit}) => () => vue.h('input', {
        value: props.modelValue,
        onInput: (event: Event) => emit('update:modelValue', (event.target as HTMLInputElement).value),
      }),
    }),
  }
})

const filter = ref<SavedFilter | null>(null)
const onClose = vi.fn(() => { filter.value = null })
let unmount: (() => void) | undefined

beforeEach(() => {
  vi.clearAllMocks()
  vi.spyOn(console, 'error').mockImplementation(() => {})
  filter.value = {id: 7, name: 'Old', icon: 'star'} as SavedFilter
  const app = createApp(defineComponent({render: () => h(DialogFilterRename, {filter: filter.value, onClose})}))
  app.mount(document.body.appendChild(document.createElement('div')))
  unmount = () => app.unmount()
})

afterEach(() => {
  unmount?.()
  document.body.innerHTML = ''
  vi.restoreAllMocks()
})

async function type(value: string) {
  const input = document.querySelector('input')!
  input.value = value
  input.dispatchEvent(new Event('input'))
  await nextTick()
}

it('saves the new name with the icon, closes and refreshes the list', async () => {
  api.updateSavedFilter.mockResolvedValue({})
  expect(frame.props.guard.dirty.value).toBe(false)
  await type(' New ')
  expect(frame.props.guard.dirty.value).toBe(true)

  await frame.props.buttons[0].action()
  await nextTick()
  expect(api.updateSavedFilter).toHaveBeenCalledWith(7, {name: 'New', icon: 'star'})
  expect(frame.props.modelValue).toBe(false)
  expect(getSavedFilters).toHaveBeenCalledOnce()
})

it('stays open with the typed name and shows the reason when saving fails', async () => {
  const error = new Error('offline')
  api.updateSavedFilter.mockRejectedValue(error)
  await type('New')

  await frame.props.buttons[0].action()
  await nextTick()
  expect(notifyRequestError).toHaveBeenCalledWith(error)
  expect(onClose).not.toHaveBeenCalled()
  expect(frame.props.modelValue).toBe(true)
  expect(document.querySelector('input')!.value).toBe('New')
})
