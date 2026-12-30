import {readFileSync} from 'node:fs'
import {join} from 'node:path'
import {compile} from '@vue/compiler-dom'
import {describe, expect, it, vi} from 'vitest'
import {createApp, defineComponent, h} from 'vue'

// Exercise the actual input binding without mounting the scraper's network-backed dialog.
describe('TPDB search shortcuts', () => {
  it.each([
    ['DialogScraper.vue', 'searchPerformer'],
    ['DialogSceneScraper.vue', 'searchScenesByText'],
  ])('%s searches once on Enter without submitting the form', async (file, handler) => {
    const source = readFileSync(join(__dirname, file), 'utf8')
    const binding = source.match(/@keydown\.enter\.stop\.prevent="([^"]+)"/)?.[1]
    expect(binding).toBeTruthy()
    const search = vi.fn()
    const submit = vi.fn()
    const {code} = compile(`<input @keydown.enter.stop.prevent="${binding}" />`, {mode: 'function'})
    const Vue = await import('vue')
    const render = new Function('Vue', code)(Vue)
    const Input = defineComponent({setup: () => ({[handler]: search}), render})
    const root = document.createElement('div')
    const app = createApp(defineComponent({
      setup: () => () => h('form', {onSubmit: submit}, [h(Input)]),
    }))
    app.mount(root)
    const input = root.querySelector('input')!
    input.dispatchEvent(new KeyboardEvent('keydown', {key: 'a', bubbles: true}))
    expect(search).not.toHaveBeenCalled()
    const event = new KeyboardEvent('keydown', {key: 'Enter', bubbles: true, cancelable: true})
    input.dispatchEvent(event)
    expect(search).toHaveBeenCalledTimes(1)
    expect(event.defaultPrevented).toBe(true)
    expect(submit).not.toHaveBeenCalled()
    app.unmount()
  })
})

describe('manual scene search', () => {
  // Automatic apply has its own button; opening the search must never write to the library.
  it('does not run the automatic apply', () => {
    const source = readFileSync(join(__dirname, 'DialogSceneScraper.vue'), 'utf8')
    expect(source).not.toMatch(/autoScrapeMedia|matchAndAutoApply|autoApplySceneToMedia/)
  })
})
