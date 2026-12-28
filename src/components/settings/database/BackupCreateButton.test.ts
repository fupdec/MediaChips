import {afterEach, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, reactive} from 'vue'
import BackupCreateButton from './BackupCreateButton.vue'

vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('vuetify/directives', () => ({Tooltip: {}}))
const {element} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {
    element: (tag: string) => ({
      setup: (_: unknown, {attrs, slots}: any) => () => h(tag, attrs, [attrs.title as string, slots.default?.()]),
    }),
  }
})
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: element('button')}))
vi.mock('vuetify/lib/components/VList/index.mjs', () => ({VList: element('div'), VListItem: element('div')}))
vi.mock('vuetify/lib/components/VMenu/index.mjs', async () => {
  const {h} = await import('vue')
  return {VMenu: {setup: (_: unknown, {slots}: any) => () => h('div', [slots.activator?.({props: {}}), slots.default?.()])}}
})

let cleanup: (() => void) | undefined
afterEach(() => cleanup?.())

function mount() {
  const host = document.createElement('div')
  const onCreate = vi.fn()
  const onMain = vi.fn()
  const props = reactive({disabled: false, loading: false})
  const app = createApp({
    render: () => h(BackupCreateButton, {...props, onCreate}, {
      default: () => h('button', {class: 'main', onClick: onMain}, 'Create'),
    }),
  })
  app.directive('tooltip', {})
  app.mount(host)
  cleanup = () => app.unmount()
  const item = (key: string) => Array.from(host.querySelectorAll<HTMLElement>('div'))
    .find(node => node.getAttribute('title') === `settings_labels.database.${key}`)!
  return {host, onCreate, onMain, props, item}
}

it('offers full and database-only backups separately from the main action', () => {
  const {host, onCreate, onMain, item} = mount()
  host.querySelector<HTMLButtonElement>('.main')!.click()
  expect(onMain).toHaveBeenCalledOnce()
  expect(onCreate).not.toHaveBeenCalled()

  item('create_backup_db_only').click()
  expect(onCreate).toHaveBeenLastCalledWith(true)
  item('backup_kind_manual').click()
  expect(onCreate).toHaveBeenLastCalledWith(false)
})

it('blocks additional backup actions while a backup is running or blocked', async () => {
  const {host, onCreate, props, item} = mount()
  const toggle = host.querySelector<HTMLButtonElement>('.backup-create-button__toggle')!
  props.loading = true
  await nextTick()
  expect(toggle.disabled).toBe(true)
  item('create_backup_db_only').click()
  props.loading = false
  props.disabled = true
  await nextTick()
  expect(toggle.disabled).toBe(true)
  item('create_backup_db_only').click()
  expect(onCreate).not.toHaveBeenCalled()
})
