import {afterEach, describe, expect, it, vi} from 'vitest'
import {createApp, nextTick} from 'vue'
import ContextMenuNested from './ContextMenuNested.vue'
import type {ContextMenuEntry} from '@/types/stores'

const {xs, h, menu} = await vi.hoisted(async () => {
  const vue = await import('vue')
  return {xs: vue.ref(false), h: vue.h, menu: {show: true, setEntryShown: vi.fn()}}
})
vi.mock('vuetify', () => ({useDisplay: () => ({xs})}))
vi.mock('@/stores/contextMenu', () => ({useContextMenu: () => menu}))
const {stub} = vi.hoisted(() => ({stub: (tag: string, className: string) => ({
  setup: (_: unknown, {slots, attrs}: any) => () => h(tag, {...attrs, class: className}, [
    slots.activator?.({props: {}}), slots.prepend?.(), slots.default?.(),
  ]),
})}))
vi.mock('vuetify/lib/components/VList/index.mjs', () => ({
  VList: stub('div', 'v-list'),
  VListItem: stub('button', 'v-list-item'),
  VListItemTitle: stub('span', 'v-list-item-title'),
  VListGroup: stub('div', 'v-list-group'),
}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: stub('i', 'v-icon')}))

let cleanup: (() => void) | undefined
afterEach(() => { cleanup?.(); xs.value = false; menu.show = true; vi.clearAllMocks() })

function mount(disabled = false) {
  const action = vi.fn()
  const item: ContextMenuEntry = {
    type: 'menu', name: 'Parent', disabled,
    menu: [
      {type: 'item', name: 'Blocked', disabled: true, action},
      {type: 'item', name: 'Allowed', action},
    ],
  }
  const host = document.createElement('div')
  document.body.append(host)
  const app = createApp(ContextMenuNested, {item})
  app.mount(host)
  cleanup = () => { app.unmount(); host.remove() }
  return {host, action}
}

const child = (name: string) => [...document.querySelectorAll<HTMLButtonElement>('button')]
  .find(button => button.textContent?.trim().endsWith(name))!

describe('nested context menu availability', () => {
  it.each([false, true])('blocks disabled children with mobile=%s', async (mobile) => {
    xs.value = mobile
    const {host, action} = mount()
    if (!mobile) host.querySelector('button')!.click()
    await nextTick()
    expect(child('Blocked').disabled).toBe(true)
    // Dispatch directly as well: the handler must guard disabled actions itself.
    child('Blocked').dispatchEvent(new MouseEvent('click', {bubbles: true}))
    expect(action).not.toHaveBeenCalled()
    expect(menu.show).toBe(true)
    child('Allowed').click()
    expect(action).toHaveBeenCalledOnce()
    expect(menu.show).toBe(false)
  })

  it('does not open a disabled parent even when a hover event is dispatched', async () => {
    const {host} = mount(true)
    host.querySelector('button')!.dispatchEvent(new MouseEvent('mouseenter'))
    await nextTick()
    expect(document.querySelector('.app-context-menu--nested')).toBeNull()
  })

  it('opens with the keyboard and restores focus when closing', async () => {
    const {host} = mount()
    const activator = host.querySelector('button')!
    activator.dispatchEvent(new KeyboardEvent('keydown', {key: 'ArrowRight', bubbles: true}))
    await nextTick()
    expect(document.querySelector('.app-context-menu--nested')).not.toBeNull()
    child('Allowed').dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape', bubbles: true}))
    await nextTick()
    expect(document.querySelector('.app-context-menu--nested')).toBeNull()
    expect(document.activeElement).toBe(activator)
  })
})
