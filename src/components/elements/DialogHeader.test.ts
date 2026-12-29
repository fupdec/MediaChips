import {afterEach, beforeAll, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, ref} from 'vue'
import {createVuetify} from 'vuetify'
// @ts-expect-error the prebuilt bundle has no typings; unlike lib/ it does not import CSS files
import {components} from 'vuetify/dist/vuetify.esm.js'
import DialogHeader from './DialogHeader.vue'
import DialogUnsaved from '@/components/dialogs/DialogUnsaved.vue'

const real = vi.hoisted(() => async (name: string) => {
  // @ts-expect-error see the import above
  const bundle = await import('vuetify/dist/vuetify.esm.js')
  return Object.fromEntries(Object.entries(bundle.components).filter(([key]) => key.startsWith(name)))
})
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => real('VBtn'))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => real('VIcon'))
vi.mock('vuetify/lib/components/VTooltip/index.mjs', () => real('VTooltip'))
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

// Real Vuetify overlays: the header relies on their parent chain, active class and inline z-index.
async function mount(headerProps: Record<string, unknown> = {}, persistent = true) {
  const onClose = vi.fn()
  const onSave = vi.fn()
  const onDiscard = vi.fn()
  const asking = ref(false)
  const app = createApp({
    render: () => [
      h(components.VDialog, {modelValue: true, persistent}, {
        default: () => h(DialogHeader, {
          header: 'Test', closable: true, onClose,
          buttons: [{text: 'Save', shortcut: 'mod+s', action: onSave}], ...headerProps,
        }),
      }),
      h(DialogUnsaved, {modelValue: asking.value, 'onUpdate:modelValue': (v: boolean) => { asking.value = v }, onDiscard}),
    ],
  })
  app.use(createVuetify())
  app.mount(document.body.appendChild(document.createElement('div')))
  unmount = () => app.unmount()
  await settle()
  return {onClose, onSave, onDiscard, asking}
}

const press = (init: KeyboardEventInit) =>
  document.body.dispatchEvent(new KeyboardEvent('keydown', {bubbles: true, cancelable: true, ...init}))
const closeTitle = () => document.querySelector('.dialog-header__close')?.getAttribute('title')

it('keeps the tone gradient without a top stripe', async () => {
  await mount({tone: 'error'})
  const header = document.querySelector('.dialog-header') as HTMLElement
  expect(header.style.getPropertyValue('--dh-tone')).toBe('var(--v-theme-error)')
  expect(document.querySelector('.dialog-header__stripe')).toBeNull()
})

it('closes a persistent dialog on Esc and says so', async () => {
  const {onClose} = await mount()
  expect(closeTitle()).toBe('common.close (Esc)')
  press({key: 'Escape'})
  expect(onClose).toHaveBeenCalledOnce()
})

it.each([{closeDisabled: true}, {escCloses: false}])('neither closes nor promises Esc with %o', async (props) => {
  const {onClose} = await mount(props)
  expect(closeTitle()).toBe('common.close')
  press({key: 'Escape'})
  expect(onClose).not.toHaveBeenCalled()
})

it('leaves Esc of a non-persistent dialog to Vuetify', async () => {
  const {onClose} = await mount({}, false)
  expect(closeTitle()).toBe('common.close (Esc)')
  press({key: 'Escape'})
  expect(onClose).not.toHaveBeenCalled()
})

it('runs the save button on the hotkey unless it is disabled', async () => {
  const {onSave} = await mount()
  press({key: 's', ctrlKey: true})
  expect(onSave).toHaveBeenCalledOnce()
  unmount?.()
  const disabled = vi.fn()
  await mount({buttons: [{text: 'Save', shortcut: 'mod+s', disabled: true, action: disabled}]})
  press({key: 's', ctrlKey: true})
  expect(disabled).not.toHaveBeenCalled()
})

it('Esc in the unsaved question keeps editing and does not reach the dialog below', async () => {
  const {onClose, onDiscard, onSave, asking} = await mount()
  asking.value = true
  await settle()
  press({key: 's', ctrlKey: true})
  expect(onSave).not.toHaveBeenCalled()
  press({key: 'Escape'})
  await settle()
  expect(asking.value).toBe(false)
  expect(onDiscard).not.toHaveBeenCalled()
  expect(onClose).not.toHaveBeenCalled()
})
