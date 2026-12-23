import {afterEach, expect, it, vi} from 'vitest'
import {createApp, h} from 'vue'
import {isTopOverlay, useDialogHotkeys} from './useDialogHotkeys'

const cleanups: Array<() => void> = []
afterEach(() => {
  cleanups.splice(0).forEach(fn => fn())
  document.body.innerHTML = ''
})

function overlay(zIndex: number, cls = 'v-dialog') {
  const el = document.createElement('div')
  el.className = `v-overlay v-overlay--active ${cls}`
  el.style.zIndex = String(zIndex)
  el.append(document.createElement('input'))
  document.body.append(el)
  return el
}

function mount(root: HTMLElement, options: {canEscape?: boolean} = {}) {
  const onEscape = vi.fn()
  const save = vi.fn()
  const app = createApp({
    setup() {
      useDialogHotkeys({
        element: () => root.querySelector('input'),
        canEscape: () => options.canEscape ?? true,
        onEscape,
        save: () => save,
      })
      return () => h('div')
    },
  })
  app.mount(document.createElement('div'))
  cleanups.push(() => app.unmount())
  return {onEscape, save}
}

const press = (el: Element, init: KeyboardEventInit) => {
  const event = new KeyboardEvent('keydown', {bubbles: true, cancelable: true, ...init})
  el.querySelector('input')!.dispatchEvent(event)
  return event
}

it('sends Esc only to the top dialog', () => {
  const lower = overlay(2400)
  const upper = overlay(2410)
  const a = mount(lower)
  const b = mount(upper)
  press(upper, {key: 'Escape'})
  expect(a.onEscape).not.toHaveBeenCalled()
  expect(b.onEscape).toHaveBeenCalledOnce()
})

it('leaves Esc to an open menu even when the menu closes before the event bubbles', () => {
  const dialog = overlay(2400)
  const menu = overlay(2410, 'v-menu')
  const {onEscape} = mount(dialog)
  dialog.querySelector('input')!.addEventListener('keydown', () => menu.remove())
  press(dialog, {key: 'Escape'})
  expect(onEscape).not.toHaveBeenCalled()
  press(dialog, {key: 'Escape'})
  expect(onEscape).toHaveBeenCalledOnce()
})

it('ignores Esc that a field used, that ends IME input, or that is not allowed', () => {
  const dialog = overlay(2400)
  const {onEscape} = mount(dialog)
  press(dialog, {key: 'Escape', isComposing: true})
  dialog.querySelector('input')!.addEventListener('keydown', event => event.preventDefault())
  press(dialog, {key: 'Escape'})
  expect(onEscape).not.toHaveBeenCalled()

  const busy = overlay(2410)
  const blocked = mount(busy, {canEscape: false})
  press(busy, {key: 'Escape'})
  expect(blocked.onEscape).not.toHaveBeenCalled()
})

it('saves on Ctrl/⌘+S in any layout, over menus but not under another dialog', () => {
  const dialog = overlay(2400)
  const {save} = mount(dialog)
  expect(press(dialog, {key: 's', metaKey: true}).defaultPrevented).toBe(true)
  press(dialog, {key: 'ы', code: 'KeyS', ctrlKey: true})
  overlay(2410, 'v-menu')
  press(dialog, {key: 's', ctrlKey: true})
  expect(save).toHaveBeenCalledTimes(3)
  press(dialog, {key: 's', ctrlKey: true, repeat: true})
  press(dialog, {key: 's'})
  overlay(2420)
  press(dialog, {key: 's', ctrlKey: true})
  expect(save).toHaveBeenCalledTimes(3)
})

it('does not count tooltips and closed overlays as dialogs', () => {
  const dialog = overlay(2400)
  overlay(3000, 'v-tooltip')
  expect(isTopOverlay(dialog)).toBe(true)
  dialog.classList.remove('v-overlay--active')
  expect(isTopOverlay(dialog)).toBe(false)
})
