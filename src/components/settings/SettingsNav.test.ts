import {readFileSync} from 'node:fs'
import {resolve} from 'node:path'
import {parse} from '@vue/compiler-sfc'
import {afterEach, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, reactive, type App} from 'vue'
import SettingsNav, {type SettingsNavItem} from './SettingsNav.vue'
import {CORE_SETTINGS_TABS} from '@/utils/settingsNavigation'

const {stub} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {stub: {setup: (_: unknown, {slots}: any) => () => h('div', slots.default?.())}}
})

vi.mock('vuetify/lib/components/VList/index.mjs', () => ({
  VList: stub, VListItem: stub, VListItemTitle: stub,
}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: stub}))
vi.mock('vuetify', () => ({useDisplay: () => ({smAndDown: {value: false}})}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))

let app: App, host: HTMLDivElement
afterEach(() => { app?.unmount(); host?.remove() })

function mount(items: SettingsNavItem[], sections: Array<{section: string; title: string; href: string; groupTitle?: string}> = [{section: 'tags', title: 'Tags', href: '#tags'}]) {
  const state = reactive({items})
  host = document.createElement('div')
  document.body.append(host)
  app = createApp({render: () => h(SettingsNav, {
    modelValue: 'library',
    items: state.items,
    sections,
  })})
  app.mount(host)
  return state
}

function outline() {
  return [...host.querySelectorAll('.settings-nav__group-gap, .settings-nav__item, .settings-nav__contents a')]
    .map(element => {
      if (element.classList.contains('settings-nav__group-gap')) return 'gap'
      if (!element.classList.contains('settings-nav__item')) return element.textContent?.trim()
      return element.firstElementChild?.textContent?.trim()
    })
}

it('separates groups with spacing and keeps expanded contents under their section', () => {
  mount([...CORE_SETTINGS_TABS, {value: 'custom', icon: '', labelKey: 'custom', descKey: 'custom'}])
  expect(outline()).toEqual([
    'settingsLayout.general', 'settingsLayout.appearance', 'settingsLayout.viewing',
    'gap',
    'settingsLayout.library', 'Tags', 'settingsLayout.processing', 'settingsLayout.maintenance',
    'gap',
    'settingsLayout.copies', 'settingsLayout.connections', 'settingsLayout.database',
    'gap',
    'settingsLayout.plugins', 'settingsLayout.about', 'custom',
  ])
  expect(host.querySelectorAll('h2')).toHaveLength(0)
})

it('keeps grouped headings and hides a heading that only repeats its single link', () => {
  mount([...CORE_SETTINGS_TABS], [
    {section: 'availability', title: 'File availability', href: '#availability'},
    {section: 'missing', title: 'Restore paths', href: '#missing', groupTitle: 'Moved files'},
    {section: 'copies', title: 'How copies are recognized', href: '#copies', groupTitle: 'How copies are recognized'},
    {section: 'merge', title: 'After merging', href: '#merge', groupTitle: 'After merging'},
    {section: 'verify', title: 'File verification', href: '#verify', groupTitle: 'Verification'},
    {section: 'auto', title: 'Automatic copy discovery', href: '#auto', groupTitle: 'Verification'},
  ])
  expect([...host.querySelectorAll('.settings-nav__contents-heading')].map(element => element.textContent)).toEqual([
    'Moved files', 'Verification',
  ])
  expect([...host.querySelectorAll('.settings-nav__contents a')].map(element => element.textContent)).toEqual([
    'File availability', 'Restore paths', 'How copies are recognized', 'After merging', 'File verification', 'Automatic copy discovery',
  ])
  expect([...host.querySelectorAll('.settings-nav__contents-link--solo')].map(element => element.textContent)).toEqual([
    'How copies are recognized', 'After merging',
  ])
})

it('shows subsections of the active section without category descriptions', () => {
  mount([...CORE_SETTINGS_TABS])
  const rows = [...host.querySelectorAll('.settings-nav__item')]
  CORE_SETTINGS_TABS.forEach((item, index) => {
    expect(rows[index].textContent).toContain(item.labelKey)
    expect(rows[index].textContent).not.toContain(item.descKey)
  })
  expect(host.querySelector('.settings-nav__contents a')?.textContent).toBe('Tags')
})

it('toggles subsections of the active section and expands a newly activated section', async () => {
  const state = reactive({modelValue: 'library'})
  const selectTab = vi.fn()
  host = document.createElement('div')
  document.body.append(host)
  app = createApp({render: () => h(SettingsNav, {
    modelValue: state.modelValue,
    items: [...CORE_SETTINGS_TABS],
    sections: [{section: 'tags', title: 'Tags', href: '#tags'}],
    onSelectTab: selectTab,
  })})
  app.mount(host)

  const rows = [...host.querySelectorAll<HTMLElement>('.settings-nav__item')]
  const library = rows[CORE_SETTINGS_TABS.findIndex(item => item.value === 'library')]
  const appearance = rows[CORE_SETTINGS_TABS.findIndex(item => item.value === 'appearance')]
  const subsections = () => host.querySelector('.settings-nav__contents')

  library.click()
  await nextTick()
  expect(subsections()).toBeNull()
  expect(library.getAttribute('aria-expanded')).toBe('false')
  expect(selectTab).not.toHaveBeenCalled()

  library.click()
  await nextTick()
  expect(subsections()?.textContent).toContain('Tags')
  expect(library.getAttribute('aria-expanded')).toBe('true')

  library.click()
  await nextTick()
  appearance.click()
  expect(selectTab).toHaveBeenCalledTimes(1)
  state.modelValue = 'appearance'
  await nextTick()
  expect(appearance.nextElementSibling?.textContent).toContain('Tags')

  appearance.click()
  await nextTick()
  expect(subsections()).toBeNull()
  state.modelValue = 'library'
  await nextTick()
  expect(library.nextElementSibling?.textContent).toContain('Tags')
})

it('adds spacing only between visible groups when some sections are hidden', async () => {
  const state = mount(CORE_SETTINGS_TABS.filter(item => ['appearance', 'processing', 'maintenance', 'about'].includes(item.value)))
  expect(outline()).toEqual([
    'settingsLayout.appearance',
    'gap', 'settingsLayout.processing', 'settingsLayout.maintenance',
    'gap', 'settingsLayout.about',
  ])

  state.items = CORE_SETTINGS_TABS.filter(item => ['general', 'appearance', 'viewing'].includes(item.value))
  await nextTick()
  expect(outline()).toEqual([
    'settingsLayout.general', 'settingsLayout.appearance', 'settingsLayout.viewing',
  ])
})

it('keeps subsections in a separate stacking context below the sticky category', () => {
  mount([...CORE_SETTINGS_TABS])
  const source = readFileSync(resolve(process.cwd(), 'src/components/settings/SettingsNav.vue'), 'utf8')
  const style = document.createElement('style')
  style.textContent = parse(source).descriptor.styles[0].content
  document.head.appendChild(style)
  try {
    const contents = getComputedStyle(host.querySelector('.settings-nav__contents')!)
    expect(contents.position).toBe('relative')
    expect(contents.zIndex).toBe('0')
    expect(contents.isolation).toBe('isolate')
    expect(style.textContent).toMatch(/\.settings-nav__item\.v-list-item--active\s*\{\s*position: sticky;[^}]*z-index: 2;/)
  } finally {
    style.remove()
  }
})
