import {afterEach, expect, it, vi} from 'vitest'
import {createApp, defineComponent, h, nextTick, ref} from 'vue'
import SettingsSegmentedControl from './SettingsSegmentedControl.vue'

vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: {render: () => null}}))

let cleanup: (() => void) | undefined
afterEach(() => cleanup?.())

it('updates the selected sort and rendered order on click and keyboard input', async () => {
  const host = document.createElement('div')
  document.body.append(host)
  const app = createApp(defineComponent({
    setup() {
      const sort = ref('date')
      return () => h('div', [
        h(SettingsSegmentedControl, {
          modelValue: sort.value,
          'onUpdate:modelValue': value => { sort.value = String(value) },
          label: 'Sort by',
          items: [{value: 'date', title: 'Date'}, {value: 'size', title: 'Size'}],
        }),
        h('output', sort.value === 'date' ? 'Newest, Largest' : 'Largest, Newest'),
      ])
    },
  }))
  app.mount(host)
  cleanup = () => { app.unmount(); host.remove() }
  const buttons = host.querySelectorAll('button')
  buttons[1].click()
  await nextTick()
  expect(buttons[1].getAttribute('aria-checked')).toBe('true')
  expect(host.querySelector('output')?.textContent).toBe('Largest, Newest')
  buttons[1].dispatchEvent(new KeyboardEvent('keydown', {key: 'ArrowLeft', bubbles: true}))
  await nextTick()
  expect(buttons[0].getAttribute('aria-checked')).toBe('true')
  expect(host.querySelector('output')?.textContent).toBe('Newest, Largest')
})

it('stacks options when they do not fit and restores the row when space returns', async () => {
  const host = document.createElement('div')
  document.body.append(host)
  let available = 400
  let resize = () => {}
  vi.stubGlobal('ResizeObserver', class {
    constructor(callback: () => void) { resize = callback }
    observe() {}
    disconnect() {}
  })
  const rect = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    const width = this.getAttribute('aria-hidden') === 'true' ? 300 : available
    return {width} as DOMRect
  })
  const rects = vi.spyOn(HTMLElement.prototype, 'getClientRects').mockReturnValue([{} as DOMRect] as unknown as DOMRectList)
  const app = createApp(defineComponent({
    setup: () => () => h(SettingsSegmentedControl, {
      modelValue: 'a',
      label: 'Comparison',
      items: [{value: 'a', title: 'Strict'}, {value: 'b', title: 'Balanced'}, {value: 'c', title: 'Loose'}],
    }),
  }))
  app.mount(host)
  cleanup = () => {
    app.unmount()
    host.remove()
    rect.mockRestore()
    rects.mockRestore()
    vi.unstubAllGlobals()
  }
  const control = host.querySelector('[role="radiogroup"]')!
  expect(control.classList.contains('settings-segmented--stacked')).toBe(false)

  available = 200
  resize()
  await vi.waitFor(() => expect(control.classList.contains('settings-segmented--stacked')).toBe(true))
  expect(host.querySelectorAll('[role="radio"]')).toHaveLength(3)
  expect(control.querySelector('[aria-checked="true"]')?.textContent).toContain('Strict')

  available = 400
  resize()
  await vi.waitFor(() => expect(control.classList.contains('settings-segmented--stacked')).toBe(false))
})
