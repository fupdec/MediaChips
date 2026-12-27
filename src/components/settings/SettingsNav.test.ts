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

function mount(items: SettingsNavItem[]) {
  const state = reactive({items})
  host = document.createElement('div')
  document.body.append(host)
  app = createApp({render: () => h(SettingsNav, {
    modelValue: 'library',
    items: state.items,
  })})
  app.mount(host)
  return state
}

function outline() {
  return [...host.querySelectorAll('.settings-nav__group-gap, .settings-nav__item')]
    .map(element => {
      if (element.classList.contains('settings-nav__group-gap')) return 'gap'
      return element.firstElementChild?.textContent?.trim()
    })
}

it('separates groups with spacing and shows only top-level sections', () => {
  mount([...CORE_SETTINGS_TABS, {value: 'custom', icon: '', labelKey: 'custom', descKey: 'custom'}])
  expect(outline()).toEqual([
    'settingsLayout.general', 'settingsLayout.appearance', 'settingsLayout.viewing',
    'gap',
    'settingsLayout.library', 'settingsLayout.processing', 'settingsLayout.maintenance',
    'gap',
    'settingsLayout.copies', 'settingsLayout.connections', 'settingsLayout.database',
    'gap',
    'settingsLayout.plugins', 'settingsLayout.about', 'custom',
  ])
  expect(host.querySelectorAll('h2')).toHaveLength(0)
  expect(host.querySelectorAll('.settings-nav a')).toHaveLength(0)
  expect(host.querySelector('.settings-nav__description')).toBeNull()
  const rows = [...host.querySelectorAll('.settings-nav__item')]
  CORE_SETTINGS_TABS.forEach((item, index) => {
    expect(rows[index].textContent).toContain(item.labelKey)
    expect(rows[index].textContent).not.toContain(item.descKey)
  })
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
