import {afterEach, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, ref, type App} from 'vue'
import SettingsMaintenanceRow from './SettingsMaintenanceRow.vue'

let app: App | undefined
let root: HTMLElement | undefined

afterEach(() => {
  app?.unmount()
  root?.remove()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

it('moves wide actions below the description and restores the row when space becomes available', async () => {
  let width = 960
  let resize = () => {}
  vi.stubGlobal('ResizeObserver', class {
    constructor(callback: () => void) { resize = callback }
    observe() {}
    unobserve() {}
    disconnect() {}
  })
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(function (this: HTMLElement) {
    return this.classList.contains('maintenance-row') ? width : 0
  })
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    return {width: Number(this.dataset.width || 0)} as DOMRect
  })

  const showDownload = ref(true)
  root = document.createElement('div')
  document.body.appendChild(root)
  app = createApp({
    render: () => h(SettingsMaintenanceRow, null, {
      default: () => [
        h('div', {class: 'health-section-header'}, 'Semantic search'),
        h('div', {class: 'maintenance-row__actions', style: {columnGap: '8px'}}, [
          showDownload.value ? h('button', {'data-width': '400'}, 'Download model') : null,
          h('button', {'data-width': '190'}, 'Start'),
          h('button', {'data-width': '220'}, 'Refresh'),
        ]),
      ],
    }),
  })
  app.mount(root)
  const row = root.querySelector('.maintenance-row')!
  await nextTick()
  expect(row.classList.contains('maintenance-row--stacked')).toBe(true)

  width = 1400
  resize()
  await nextTick()
  expect(row.classList.contains('maintenance-row--stacked')).toBe(false)

  width = 960
  resize()
  await nextTick()
  expect(row.classList.contains('maintenance-row--stacked')).toBe(true)

  showDownload.value = false
  await nextTick()
  await vi.waitFor(() => expect(row.classList.contains('maintenance-row--stacked')).toBe(false))

  width = 600
  resize()
  await nextTick()
  expect(row.classList.contains('maintenance-row--stacked')).toBe(true)
})
