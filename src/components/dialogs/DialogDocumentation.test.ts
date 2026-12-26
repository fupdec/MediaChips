import {createPinia, setActivePinia} from 'pinia'
import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createApp, nextTick, type App} from 'vue'
import DialogDocumentation from './DialogDocumentation.vue'

const state = vi.hoisted(() => ({
  width: 390,
  show: (_id: unknown) => {},
  activate: (_ids: string[]) => {},
}))
const plain = vi.hoisted(() => async (tag: string, ...names: string[]) => {
  const {h} = await vi.importActual<typeof import('vue')>('vue')
  return Object.fromEntries(names.map(name => [name, {
    render(this: {$slots: {default?: () => never}}) { return h(tag, this.$slots.default?.()) },
  }]))
})
vi.mock('vuetify/lib/components/VDialog/index.mjs', () => plain('div', 'VDialog'))
vi.mock('vuetify/lib/components/VCard/index.mjs', () => plain('div', 'VCard', 'VCardText'))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => plain('button', 'VBtn'))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => plain('i', 'VIcon'))
vi.mock('vuetify/lib/components/VAlert/index.mjs', () => plain('div', 'VAlert'))
vi.mock('vuetify/lib/components/VDivider/index.mjs', () => plain('hr', 'VDivider'))
vi.mock('vuetify/lib/components/VTreeview/index.mjs', () => ({
  VTreeview: {
    emits: ['update:activated', 'update:opened'],
    setup(_props: unknown, {emit}: {emit: (name: string, ids: string[]) => void}) {
      state.activate = ids => emit('update:activated', ids)
      return () => null
    },
  },
}))
vi.mock('vuetify/directives', () => ({Tooltip: {}}))
vi.mock('vuetify', async () => {
  const {ref} = await vi.importActual<typeof import('vue')>('vue')
  return {useDisplay: () => ({xs: ref(state.width < 600), width: ref(state.width)})}
})
vi.mock('vue-router', () => ({useRouter: () => ({push: vi.fn()})}))
vi.mock('vue-i18n', async () => {
  const {ref} = await vi.importActual<typeof import('vue')>('vue')
  return {useI18n: () => ({t: (key: string) => key, locale: ref('en')})}
})
vi.mock('@/composable/appShell', () => ({
  registerAppShellHandler: (_name: string, handler: (id: unknown) => void) => {
    state.show = handler
    return () => {}
  },
}))
vi.mock('@/components/elements/DialogHeader.vue', () => ({default: {render: () => null}}))
vi.mock('@/components/settings/SettingsSearch.vue', () => ({default: {render: () => null}}))
vi.mock('@/assets/Documentation', () => ({default: [
  {id: 'first', name: 'First', content: 'one'},
  {id: 'second', name: 'Second', content: 'two'},
]}))
vi.mock('@/assets/DocumentationTranslations', () => ({localizeDocumentation: (items: unknown) => items}))

let app: App
let host: HTMLElement

function mountDialog(width: number) {
  state.width = width
  host = document.createElement('div')
  app = createApp(DialogDocumentation)
  app.use(createPinia())
  app.mount(host)
}

const visible = (selector: string) => host.querySelector<HTMLElement>(selector)?.style.display !== 'none'
const panes = () => ({contents: visible('.treeview-column'), article: visible('.content-column')})

beforeEach(() => setActivePinia(createPinia()))
afterEach(() => app.unmount())

it('shows the contents or the article on a narrow screen, with a way back', async () => {
  mountDialog(390)
  await nextTick()
  expect(panes()).toEqual({contents: true, article: false})

  state.activate(['second'])
  await nextTick()
  expect(panes()).toEqual({contents: false, article: true})
  expect(host.querySelector('.html-content')?.textContent).toBe('two')

  host.querySelector<HTMLElement>('.documentation-back')!.click()
  await nextTick()
  expect(panes()).toEqual({contents: true, article: false})

  // The tree reports a tap on the active article as clearing the choice.
  state.activate([])
  await nextTick()
  expect(panes()).toEqual({contents: false, article: true})
  expect(host.querySelector('.html-content')?.textContent).toBe('two')
})

it('opens the requested article at once on a narrow screen', async () => {
  mountDialog(390)
  state.show('second')
  await nextTick()
  await nextTick()
  expect(panes()).toEqual({contents: false, article: true})
})

it('keeps both side by side on a wide screen', async () => {
  mountDialog(1366)
  state.activate(['second'])
  await nextTick()
  expect(panes()).toEqual({contents: true, article: true})
  expect(host.querySelector('.documentation-back')).toBeNull()
})
