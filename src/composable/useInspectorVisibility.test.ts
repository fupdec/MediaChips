import {createPinia, setActivePinia} from 'pinia'
import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {effectScope, nextTick, reactive, type EffectScope} from 'vue'

const settings = reactive({inspectorCollapsed: '0'})
const items = reactive({selection: [] as number[], selected_last: null as number | null})
vi.mock('@/stores/settings', () => ({useSettingsStore: () => settings}))
vi.mock('@/stores/items', () => ({useItemsStore: () => items}))
vi.mock('@/services/settingsService', () => ({
  setOption: vi.fn((value: string) => { settings.inspectorCollapsed = value }),
}))

let scope: EffectScope
let inspector: {inspectorOpen: {value: boolean}; toggleInspector: () => void}
let delay: number

beforeEach(async () => {
  vi.useFakeTimers()
  // The "already needed" flag lives for the session: every test starts a new one.
  vi.resetModules()
  setActivePinia(createPinia())
  settings.inspectorCollapsed = '0'
  Object.assign(items, {selection: [], selected_last: null})
  const module = await import('./useInspectorVisibility')
  delay = module.INSPECTOR_OPEN_DELAY_MS
  scope = effectScope()
  scope.run(() => {
    module.useInspectorAutoOpen()
    inspector = module.useInspectorVisibility()
  })
})

afterEach(() => {
  scope.stop()
  vi.useRealTimers()
})

async function select(...ids: number[]) {
  Object.assign(items, {selection: ids, selected_last: ids.at(-1) ?? null})
  await nextTick()
}

it('stays hidden until something is selected, then stays open without a selection', async () => {
  vi.advanceTimersByTime(delay * 2)
  expect(inspector.inspectorOpen.value).toBe(false)
  await select(1)
  vi.advanceTimersByTime(delay)
  expect(inspector.inspectorOpen.value).toBe(true)
  await select()
  expect(inspector.inspectorOpen.value).toBe(true)
})

it('does not move the cards between the clicks of a double click', async () => {
  await select(1)
  vi.advanceTimersByTime(delay - 1)
  await select(1, 2)
  vi.advanceTimersByTime(delay - 1)
  expect(inspector.inspectorOpen.value).toBe(false)
  vi.advanceTimersByTime(1)
  expect(inspector.inspectorOpen.value).toBe(true)
})

it('does not open for a selection that is already gone', async () => {
  await select(1)
  await select()
  vi.advanceTimersByTime(delay * 2)
  expect(inspector.inspectorOpen.value).toBe(false)
})

it('keeps the panel closed when the user has hidden it', async () => {
  settings.inspectorCollapsed = '1'
  await select(1)
  vi.advanceTimersByTime(delay)
  expect(inspector.inspectorOpen.value).toBe(false)
})

it('opens by hand before any selection, closes and opens again', () => {
  inspector.toggleInspector()
  expect(inspector.inspectorOpen.value).toBe(true)
  inspector.toggleInspector()
  expect(inspector.inspectorOpen.value).toBe(false)
  expect(settings.inspectorCollapsed).toBe('1')
  inspector.toggleInspector()
  expect(inspector.inspectorOpen.value).toBe(true)
})
