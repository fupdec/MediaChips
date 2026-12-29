import {afterEach, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, type App} from 'vue'
import SettingsSearch from './SettingsSearch.vue'
import type {SettingsSearchItem} from '@/utils/settingsNavigation'

const {overlay, textField} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {
    overlay: {
      props: ['modelValue'],
      setup: (props: {modelValue?: boolean}, {slots}: any) => () => h('div', [
        slots.activator?.({props: {}}),
        props.modelValue ? slots.default?.() : null,
      ]),
    },
    textField: {
      props: ['modelValue', 'id'],
      emits: ['update:modelValue'],
      setup: (props: {modelValue?: string | null; id?: string}, {emit}: any) => () => h('input', {
        id: props.id,
        value: props.modelValue ?? '',
        onInput: (event: Event) => emit('update:modelValue', (event.target as HTMLInputElement).value),
      }),
    },
  }
})

vi.mock('vuetify/lib/components/VOverlay/index.mjs', () => ({VOverlay: overlay}))
vi.mock('vuetify/lib/components/VTextField/index.mjs', () => ({VTextField: textField}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({
  VIcon: {setup: () => () => h('i')},
}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))

const items: SettingsSearchItem[] = [
  {section: 'plugins', tab: 'plugins', title: 'Plugins', category: 'Plugins', terms: ['Plugins']},
  {section: 'video_player', tab: 'viewing', title: 'Video Player', category: 'Viewing', terms: ['Conversion quality']},
]

let app: App, host: HTMLDivElement
afterEach(() => { app?.unmount(); host?.remove() })

it('keeps a single typed letter instead of completing a settings title', async () => {
  host = document.createElement('div')
  document.body.append(host)
  app = createApp({
    render: () => h(SettingsSearch, {items}),
  })
  app.mount(host)

  const input = host.querySelector<HTMLInputElement>('#settings-search')!
  input.value = 'P'
  input.dispatchEvent(new Event('input'))
  await nextTick()

  expect(input.value).toBe('P')
  expect(host.textContent).toContain('Plugins')
  expect(host.textContent).toContain('Video Player')
})
