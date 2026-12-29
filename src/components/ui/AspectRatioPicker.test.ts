import {createApp, h, nextTick, ref, type App} from 'vue'
import {afterEach, expect, it, vi} from 'vitest'
import AspectRatioPicker from './AspectRatioPicker.vue'

vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: {render: () => null}}))
vi.mock('vuetify/lib/components/VTextField/index.mjs', () => ({VTextField: {
  props: ['modelValue'],
  emits: ['update:modelValue'],
  setup(props: {modelValue: number}, {emit}: {emit: (event: string, value: unknown) => void}) {
    return () => h('input', {
      value: props.modelValue,
      onInput: (event: Event) => emit('update:modelValue', Number((event.target as HTMLInputElement).value)),
    })
  },
}}))

let app: App
let host: HTMLElement
afterEach(() => app.unmount())

function mount(initial: number | null, allowAuto = true) {
  const model = ref(initial)
  host = document.createElement('div')
  app = createApp(() => h(AspectRatioPicker, {
    modelValue: model.value,
    allowAuto,
    'onUpdate:modelValue': (value: number | null | undefined) => { model.value = value ?? null },
  }))
  app.mount(host)
  return model
}
const cards = () => [...host.querySelectorAll('button')]
const active = () => cards().find(card => card.getAttribute('aria-pressed') === 'true')?.textContent?.trim()

async function type(index: number, value: string) {
  const input = host.querySelectorAll('input')[index]
  input.value = value
  input.dispatchEvent(new Event('input'))
  await nextTick()
}

it('switches between automatic and preset ratios', async () => {
  const model = mount(null)
  expect(active()).toBe('media.type.image_aspect_auto')
  cards().find(card => card.textContent?.trim() === '2:3')!.click()
  await nextTick()
  expect(model.value).toBe(2 / 3)
  expect(active()).toBe('2:3')
  cards()[0].click()
  await nextTick()
  expect(model.value).toBeNull()
})

it('keeps the last valid custom ratio and stays on custom while typing', async () => {
  const model = mount(21 / 9)
  expect(active()).toBe('meta.settings.image_aspect_ratio_custom')
  expect([...host.querySelectorAll('input')].map(input => input.value)).toEqual(['7', '3'])
  await type(0, '3')
  expect(model.value).toBe(1)
  expect(active()).toBe('meta.settings.image_aspect_ratio_custom')
  await type(1, '0')
  expect(model.value).toBe(1)
  expect(host.textContent).toContain('image_aspect_ratio_custom_invalid')
})

it('offers no automatic ratio for tag categories and follows outside changes', async () => {
  const model = mount(1, false)
  expect(cards()).toHaveLength(5)
  model.value = 16 / 9
  await nextTick()
  expect(active()).toBe('16:9')
})
