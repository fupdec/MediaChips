import {readdirSync, readFileSync} from 'node:fs'
import {join} from 'node:path'
import {expect, it, vi} from 'vitest'
import {createApp, h, nextTick, reactive} from 'vue'
import DialogConfirm from './DialogConfirm.vue'
import en from '@/i18n/en'

const plain = vi.hoisted(() => async (...names: string[]) => {
  const {h: create} = await vi.importActual<typeof import('vue')>('vue')
  return Object.fromEntries(names.map(name => [name, {
    render(this: {$slots: {default?: () => never}}) { return create('div', this.$slots.default?.()) },
  }]))
})
vi.mock('vuetify/lib/components/VDialog/index.mjs', () => plain('VDialog'))
vi.mock('vuetify/lib/components/VCard/index.mjs', () => plain('VCard', 'VCardText', 'VCardActions'))
vi.mock('vuetify/lib/components/VAlert/index.mjs', () => plain('VAlert'))
vi.mock('vuetify/lib/components/VCheckbox/index.mjs', () => plain('VCheckbox'))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => plain('VBtn'))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => plain('VIcon'))
vi.mock('vuetify/lib/components/VGrid/index.mjs', () => plain('VSpacer'))
vi.mock('vuetify/lib/components/VTextField/index.mjs', () => plain('VTextField'))
vi.mock('@/composable/useDialogHotkeys', () => ({useDialogHotkeys: () => {}}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) =>
  key === 'media.delete_originals_warning' ? en.media.delete_originals_warning : key,
})}))

it('replaces the recovery promise and warns only when permanent deletion includes originals', async () => {
  const props = reactive({
    dialog: true,
    variant: 'delete' as const,
    text: en.media.move_to_trash_confirm,
    permanentText: `${en.media.delete_permanently_confirm}\nclip.mp4`,
    warnOriginalDeletion: true,
    checkBox: false,
    checkBox2: false,
  })
  const host = document.createElement('div')
  const app = createApp({render: () => h(DialogConfirm, props)})
  app.mount(host)
  try {
    expect(host.textContent).toContain('30 days')
    expect(host.textContent).not.toContain(en.media.delete_originals_warning)
    props.checkBox = true
    await nextTick()
    expect(host.textContent).not.toContain('30 days')
    expect(host.textContent).toContain(en.media.delete_permanently_confirm)
    expect(host.textContent).toContain('clip.mp4')
    expect(host.textContent).not.toContain(en.media.delete_originals_warning)
    props.checkBox2 = true
    await nextTick()
    expect(host.textContent).toContain(en.media.delete_originals_warning)
    props.checkBox = false
    props.checkBox2 = false
    await nextTick()
    expect(host.textContent).toContain('30 days')
    expect(host.textContent).not.toContain(en.media.delete_originals_warning)
    props.checkBox = true
    props.checkBox2 = true
    props.warnOriginalDeletion = false
    await nextTick()
    expect(host.textContent).not.toContain(en.media.delete_originals_warning)
  } finally {
    app.unmount()
  }
})

it('gives every "delete permanently" option its own text instead of the Trash promise', () => {
  const root = join(process.cwd(), 'src')
  const missing: string[] = []
  let checked = 0
  for (const name of readdirSync(root, {recursive: true, encoding: 'utf8'})) {
    if (!/\.(vue|ts)$/.test(name) || name.endsWith('.test.ts') || name.startsWith('i18n')) continue
    const source = readFileSync(join(root, name), 'utf8')
    const options = source.match(/(?:checkBoxText = |check-box-text=")(?:t|translate)\('actions\.delete_permanently'/g)?.length ?? 0
    const texts = source.match(/permanentText = (?!'')|:permanent-text="/g)?.length ?? 0
    checked += options
    if (texts < options) missing.push(name)
  }
  expect(checked).toBeGreaterThan(0)
  expect(missing).toEqual([])
})
