import {readFileSync} from 'node:fs'
import {resolve} from 'node:path'
import {expect, it} from 'vitest'
import {createApp, h, nextTick, ref} from 'vue'
import {createVuetify} from 'vuetify'
import {components} from 'vuetify/dist/vuetify.esm.js'

const {VCard, VProgressLinear} = components

it('keeps inactive card loaders hidden without changing maintenance progress bars', async () => {
  const root = document.createElement('div')
  root.className = 'settings-page--styled-sections settings-page--maintenance'
  document.body.appendChild(root)
  const style = document.createElement('style')
  style.textContent = readFileSync(resolve(process.cwd(), 'src/components/settings/settingsCards.css'), 'utf8')
  document.head.appendChild(style)

  const loading = ref(false)
  const progressActive = ref(true)
  const app = createApp({
    render: () => h('div', {class: 'settings-maintenance'}, [
      h(VCard, {class: 'settings-section settings-compact-group', loading: loading.value}, {
        default: () => h('div', {class: 'health-task'}, [
          h(VProgressLinear, {class: 'task-progress', active: progressActive.value, modelValue: 50}),
        ]),
      }),
    ]),
  })
  app.use(createVuetify())

  try {
    app.mount(root)
    const loader = root.querySelector<HTMLElement>('.v-card__loader')!
    const loaderBar = loader.querySelector<HTMLElement>('.v-progress-linear')!
    const content = root.querySelector<HTMLElement>('.health-task')!
    const progress = root.querySelector<HTMLElement>('.task-progress')!

    expect(getComputedStyle(loaderBar).height).toBe('0px')
    // jsdom does not expand padding-block into computed padding values.
    const paddingRules = Array.from(style.sheet!.cssRules).filter(
      (rule): rule is CSSStyleRule => rule instanceof CSSStyleRule
        && rule.selectorText.includes('.settings-compact-group >')
        && rule.cssText.includes('padding-block: 16px'),
    )
    expect(paddingRules).toHaveLength(1)
    expect(loader.matches(paddingRules[0].selectorText)).toBe(false)
    expect(content.matches(paddingRules[0].selectorText)).toBe(true)
    expect(getComputedStyle(progress).height).toBe('6px')

    loading.value = true
    progressActive.value = false
    await nextTick()

    expect(getComputedStyle(loaderBar).height).toBe('6px')
    expect(getComputedStyle(progress).height).toBe('0px')
  } finally {
    app.unmount()
    root.remove()
    style.remove()
  }
})
