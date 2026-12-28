import {afterEach, describe, expect, it, vi} from 'vitest'
import {createApp, h, type App} from 'vue'

const {button, stub, tooltip, badge} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {
    button: {setup: (_: unknown, {slots}: any) => () => h('button', slots.default?.())},
    stub: {render: () => null},
    tooltip: {setup: (_: unknown, {slots}: any) => () => h('div', slots.activator?.({props: {}}))},
    badge: {
      props: {content: String, dot: Boolean, location: String},
      setup: (props: any, {slots}: any) => () => (
        h('span', {class: 'badge', 'data-dot': String(props.dot), 'data-location': props.location}, [props.content, slots.default?.()])
      ),
    },
  }
})

vi.mock('vuetify', () => ({useDisplay: () => ({mdAndDown: {value: false, __v_isRef: true}})}))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: button}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: stub}))
vi.mock('vuetify/lib/components/VTooltip/index.mjs', () => ({VTooltip: tooltip}))
vi.mock('vuetify/lib/components/VBadge/index.mjs', () => ({VBadge: badge}))
vi.mock('vuetify/lib/components/VHotkey/index.mjs', () => ({VHotkey: stub}))

import AppBarButton from './AppBarButton.vue'

let app: App | null = null

function mount(props: Record<string, unknown>) {
  const host = document.createElement('div')
  app = createApp({render: () => h(AppBarButton, {text: 'Filter', icon: 'filter-outline', ...props})})
  app.mount(host)
  return host
}

afterEach(() => {
  app?.unmount()
  app = null
})

describe('AppBarButton badge', () => {
  it('shows the value on the full button', () => {
    const host = mount({badge: 3})
    const badge = host.querySelector<HTMLElement>('.badge')
    expect(badge?.textContent).toBe('3')
    expect(badge?.dataset.dot).toBe('false')
    expect(host.querySelector('button')?.getAttribute('aria-label')).toBe('Filter (3)')
  })

  it('shows only a dot at the bottom right of the icon button', () => {
    const host = mount({badge: 3, iconOnly: true})
    const badge = host.querySelector<HTMLElement>('.badge')
    expect(badge?.textContent).toBe('')
    expect(badge?.dataset.dot).toBe('true')
    expect(badge?.dataset.location).toBe('bottom end')
    expect(host.querySelector('button')?.getAttribute('aria-label')).toBe('Filter (3)')
  })

  it('shows no badge without a value', () => {
    expect(mount({badge: 0}).querySelector('.badge')).toBeNull()
  })
})
