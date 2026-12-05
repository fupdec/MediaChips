import {afterEach, describe, expect, it} from 'vitest'
import {computed, createApp, h, nextTick, ref} from 'vue'
import {useVirtualGridWindow} from './useVirtualGridWindow'

describe('virtual grid updates', () => {
  let cleanup = () => {}
  afterEach(() => cleanup())

  it('retains unchanged rows and publishes replacement items', async () => {
    const host = document.createElement('div')
    document.body.append(host)
    const items = ref(Array.from({length: 30}, (_, id) => ({id})))
    let grid!: ReturnType<typeof useVirtualGridWindow<{id: number}>>
    const app = createApp({
      setup() {
        const el = ref<HTMLElement | null>(null)
        grid = useVirtualGridWindow(computed(() => items.value), el, computed(() => ({
          size: 3, gapSize: 'default', imageGrid: true, wideImage: false,
          lineGrid: false, chipsGrid: false, lockRowHeight: true,
        })))
        return () => h('div', {ref: el})
      },
    })
    app.mount(host)
    cleanup = () => { app.unmount(); host.remove() }
    await nextTick()
    grid.updateWindow(false)
    const rows = grid.visibleRows.value
    expect(rows.length).toBeGreaterThan(0)
    grid.updateWindow(false)
    expect(grid.visibleRows.value).toBe(rows)
    items.value = [{id: 100}, ...items.value.slice(1)]
    await nextTick()
    grid.updateWindow(false)
    expect(grid.visibleRows.value).not.toBe(rows)
    expect(grid.visibleRows.value[0].items[0].id).toBe(100)
    expect(grid.visibleRows.value[1]).toBe(rows[1])
  })

  it('reads the grid width when laying out, not on every window update', async () => {
    const host = document.createElement('div')
    document.body.append(host)
    const items = ref(Array.from({length: 60}, (_, id) => ({id})))
    let widthReads = 0
    let width = 1200
    let grid!: ReturnType<typeof useVirtualGridWindow<{id: number}>>
    const app = createApp({
      setup() {
        const el = ref<HTMLElement | null>(null)
        grid = useVirtualGridWindow(computed(() => items.value), el, computed(() => ({
          size: 3, gapSize: 'auto', imageGrid: true, wideImage: false,
          lineGrid: false, chipsGrid: false, lockRowHeight: true,
        })))
        return () => h('div', {
          ref: (node) => {
            if (!node || el.value === node) return
            Object.defineProperty(node, 'clientWidth', {get: () => { widthReads += 1; return width }})
            el.value = node as HTMLElement
          },
        })
      },
    })
    app.mount(host)
    cleanup = () => { app.unmount(); host.remove() }
    await nextTick()
    grid.measureLayout()
    const columns = grid.columnCount.value
    widthReads = 0

    for (let step = 0; step < 5; step += 1) grid.updateWindow(false)
    expect(widthReads).toBe(0)

    width = 600
    grid.measureLayout()
    expect(widthReads).toBe(1)
    expect(grid.columnCount.value).toBeLessThan(columns)
  })
})
