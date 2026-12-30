import {afterEach, beforeAll, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, ref} from 'vue'
import {createVuetify} from 'vuetify'
import {useUnsavedGuard} from '@/composable/useUnsavedGuard'
import AppDialog from './AppDialog.vue'

const real = vi.hoisted(() => async (name: string) => {
  // @ts-expect-error see the import above
  const bundle = await import('vuetify/dist/vuetify.esm.js')
  return Object.fromEntries(Object.entries(bundle.components).filter(([key]) => key.startsWith(name)))
})
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => real('VBtn'))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => real('VIcon'))
vi.mock('vuetify/lib/components/VTooltip/index.mjs', () => real('VTooltip'))
vi.mock('vuetify/lib/components/VMenu/index.mjs', () => real('VMenu'))
vi.mock('vuetify/lib/components/VList/index.mjs', () => real('VList'))
vi.mock('vuetify/lib/components/VProgressLinear/index.mjs', () => real('VProgressLinear'))
vi.mock('vuetify/lib/components/VDialog/index.mjs', () => real('VDialog'))
vi.mock('vuetify/lib/components/VCard/index.mjs', () => real('VCard'))
vi.mock('vuetify/lib/components/VAlert/index.mjs', () => real('VAlert'))
vi.mock('vuetify/lib/components/VCheckbox/index.mjs', () => real('VCheckbox'))
vi.mock('vuetify/lib/components/VTextField/index.mjs', () => real('VTextField'))
vi.mock('vuetify/lib/components/VGrid/index.mjs', () => real('VSpacer'))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/composable/useWindowChromeInsets', async () => {
  const {ref: r} = await vi.importActual<typeof import('vue')>('vue')
  return {
    dialogHeaderNeedsTrafficLightsInset: () => false,
    dialogHeaderNeedsWinCaptionInset: () => false,
    useWindowChromeInsets: () => ({trafficLightsVisible: r(false), winCaptionVisible: r(false)}),
  }
})

beforeAll(() => {
  vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} })
  vi.stubGlobal('visualViewport', new EventTarget())
  Element.prototype.animate ??= (() => ({finished: Promise.resolve(), cancel() {}})) as never
})

let unmount: (() => void) | undefined
afterEach(() => {
  unmount?.()
  document.body.innerHTML = ''
})

const settle = async () => {
  await nextTick()
  await new Promise(resolve => setTimeout(resolve, 20))
}

async function mount(props: Record<string, unknown> = {}, screenWidth = 1280) {
  vi.stubGlobal('innerWidth', screenWidth)
  const onClose = vi.fn()
  const app = createApp({
    render: () => h(AppDialog, {modelValue: true, title: 'Rename', onClose, ...props}, {default: () => 'Body'}),
  })
  app.use(createVuetify())
  app.mount(document.body.appendChild(document.createElement('div')))
  unmount = () => app.unmount()
  await settle()
  return {onClose}
}

const dialog = () => document.querySelector<HTMLElement>('.v-dialog')!
const closeButton = () => document.querySelector<HTMLButtonElement>('.dialog-header__close')!
const confirmText = () => document.querySelector('.confirm-dialog__text')?.textContent

it('is announced by its title', async () => {
  await mount()
  const label = document.getElementById(dialog().getAttribute('aria-labelledby')!)
  expect(dialog().getAttribute('role')).toBe('dialog')
  expect(label?.textContent).toBe('Rename')
})

it.each([['md', '600px'], ['lg', '880px'], ['xl', '1200px']])('has a fixed width for size %s and fills a phone', async (size, width) => {
  await mount({size})
  expect(dialog().querySelector<HTMLElement>('.v-overlay__content')!.style.width).toBe(width)
  unmount?.()
  document.body.innerHTML = ''
  await mount({size}, 390)
  expect(dialog().classList.contains('v-dialog--fullscreen')).toBe(true)
})

it('keeps a small dialog a card on a phone', async () => {
  await mount({size: 'sm'}, 390)
  expect(dialog().classList.contains('v-dialog--fullscreen')).toBe(false)
})

it('asks before dropping input and stays closed to requests while saving', async () => {
  const name = ref('')
  const saving = ref(false)
  const close = vi.fn()
  const guard = useUnsavedGuard({snapshot: () => name.value, close, busy: () => saving.value})
  const {onClose} = await mount({guard})

  name.value = 'New'
  saving.value = true
  await settle()
  expect(closeButton().disabled).toBe(true)

  saving.value = false
  await settle()
  closeButton().click()
  await settle()
  expect(confirmText()).toBe('editing.discard_unsaved_confirm')
  expect(close).not.toHaveBeenCalled()

  const buttons = [...document.querySelectorAll<HTMLButtonElement>('.confirm-dialog__actions .v-btn')]
  buttons.at(-1)!.click()
  await settle()
  expect(close).toHaveBeenCalledOnce()
  expect(onClose).not.toHaveBeenCalled()
})

it('keeps the toolbar outside the scrolled content and marks the card', async () => {
  vi.stubGlobal('innerWidth', 1280)
  const app = createApp({
    render: () => h(AppDialog, {modelValue: true, title: 'List', cardClass: 'my-card', flush: true}, {
      toolbar: () => h('i', {id: 'tool'}), default: () => h('i', {id: 'body'}),
    }),
  })
  app.use(createVuetify())
  app.mount(document.body.appendChild(document.createElement('div')))
  unmount = () => app.unmount()
  await settle()
  expect(document.querySelector('.my-card #tool')?.closest('.v-card-text')).toBeNull()
  expect(document.querySelector('.my-card #body')?.closest('.v-card-text')?.classList.contains('pa-0')).toBe(true)
})

it('reports closing to the parent when there is no guard', async () => {
  const {onClose} = await mount()
  closeButton().click()
  expect(onClose).toHaveBeenCalledOnce()
})

it('opens from its activator', async () => {
  vi.stubGlobal('innerWidth', 1280)
  const open = ref(false)
  const app = createApp({
    render: () => h(AppDialog, {modelValue: open.value, title: 'Icons', onOpen: () => { open.value = true }}, {
      activator: ({props}: {props: Record<string, unknown>}) => h('button', {...props, id: 'opener'}),
      default: () => 'Body',
    }),
  })
  app.use(createVuetify())
  app.mount(document.body.appendChild(document.createElement('div')))
  unmount = () => app.unmount()
  await settle()
  expect(document.querySelector('.app-dialog')).toBeNull()

  document.querySelector<HTMLButtonElement>('#opener')!.click()
  await settle()
  expect(open.value).toBe(true)
  expect(document.querySelector('.app-dialog')).not.toBeNull()
})

it('puts the unsaved question into the same target, above the dialog', async () => {
  const player = document.body.appendChild(document.createElement('div'))
  player.id = 'player'
  const name = ref('')
  const guard = useUnsavedGuard({snapshot: () => name.value, close: vi.fn()})
  await mount({guard, attach: '#player', zIndex: 4100})
  name.value = 'New'
  await settle()
  closeButton().click()
  await settle()

  const question = document.querySelector('.confirm-dialog__text')!.closest<HTMLElement>('.v-overlay')!
  expect(player.contains(question)).toBe(true)
  expect(Number(question.style.zIndex)).toBeGreaterThan(4100)
})
