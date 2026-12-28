import {createApp, h, nextTick, ref, type App} from 'vue'
import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import FilterGoalPanel from './FilterGoalPanel.vue'

const {box, button, field} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {
    box: {setup: (_: unknown, {slots}: any) => () => h('div', slots.default?.())},
    button: {setup: (_: unknown, {slots}: any) => () => h('button', slots.default?.())},
    field: {props: ['modelValue'], emits: ['update:modelValue'], setup: (props: any, {emit}: any) => () => h('input', {value: props.modelValue, onInput: (event: any) => emit('update:modelValue', event.target.value)})},
  }
})
vi.mock('vuetify/lib/components/VAlert/index.mjs', () => ({VAlert: box}))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: button}))
vi.mock('vuetify/lib/components/VCard/index.mjs', () => ({VCard: box}))
vi.mock('vuetify/lib/components/VTextField/index.mjs', () => ({VTextField: field}))
vi.mock('vue-i18n', async (original) => ({...await original<object>(), useI18n: () => ({t: (key: string) => key})}))

const context = {today: '2026-08-07', availableFields: [
  {param: 'favorite', type: 'boolean', name: 'Favorite'}, {param: 'viewedAt', type: 'date', name: 'Viewed'},
]}
const onApply = vi.fn()
let app: App
let host: HTMLElement
const button_ = (key: string) => [...host.querySelectorAll('button')].find((item) => item.textContent?.trim() === `filter_goal.${key}`)!
async function type(text: string) {
  const input = host.querySelector('input')!
  input.value = text
  input.dispatchEvent(new Event('input'))
  await nextTick()
}
async function click(key: string) {
  button_(key).click()
  await nextTick()
}

beforeEach(() => {
  vi.useFakeTimers()
  onApply.mockReset()
  localStorage.clear()
  host = document.createElement('div')
  const shown = ref(true)
  app = createApp({render: () => h(FilterGoalPanel, {context, active: shown.value, onApply})})
  app.mount(host)
})
afterEach(() => { app.unmount(); vi.useRealTimers() })

it('applies a fully understood request at once', async () => {
  await type('favorite')
  await click('run')
  expect(onApply).toHaveBeenCalledWith(expect.objectContaining({
    run: true, replace: true, filters: [expect.objectContaining({param: 'favorite', cond: '=', val: true})],
  }))
  expect(host.querySelector('input')!.value).toBe('')
})
it('shows what was not understood instead of applying it silently', async () => {
  await type('не смотрел месяц и похожие на sunset vibe')
  await click('run')
  expect(onApply).not.toHaveBeenCalled()
  expect(host.textContent).toContain('filter_goal.partial_hint')
  expect(host.textContent).toMatch(/sunset/)
  await click('apply')
  expect(onApply).toHaveBeenCalledTimes(1)
  expect(onApply.mock.calls[0][0]).not.toHaveProperty('run')
})
it('says when nothing was recognized', async () => {
  await type('zzz qqq')
  await click('run')
  expect(onApply).not.toHaveBeenCalled()
  expect(host.textContent).toContain('filter_goal.bad_filters')
})
