import {createApp, h, nextTick, ref} from 'vue'
import {expect, it, vi} from 'vitest'
import {BULK_SHIFT} from '@/utils/bulkEditPreview'
import BulkEditFieldCard from './BulkEditFieldCard.vue'

vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({tagsById: new Map()})}))
vi.mock('@/components/meta/input/MetaInputArray.vue', () => ({default: {render: () => null}}))

vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: 'div'}))
vi.mock('vuetify/lib/components/VBtnToggle/index.mjs', () => ({VBtnToggle: 'div'}))
vi.mock('vuetify/lib/components/VTabs/index.mjs', () => ({VTabs: 'div', VTab: 'span'}))
vi.mock('vuetify/lib/components/VCheckbox/index.mjs', () => ({VCheckbox: 'div'}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: 'div'}))
vi.mock('vuetify/lib/components/VNumberInput/index.mjs', () => ({VNumberInput: 'div'}))
vi.mock('vuetify/lib/components/VRating/index.mjs', () => ({VRating: 'div'}))
vi.mock('vuetify/lib/components/VGrid/index.mjs', () => ({VSpacer: 'span'}))
vi.mock('vuetify/lib/components/VTextField/index.mjs', () => ({VTextField: 'div'}))
vi.mock('vuetify/lib/components/VTextarea/index.mjs', () => ({VTextarea: 'div'}))
vi.mock('vuetify/lib/components/VTooltip/index.mjs', () => ({VTooltip: 'div'}))

it('summarizes a range, expands without editing and lets users undo a change', async () => {
  const editType = ref(0)
  const expanded = ref(false)
  const setMode = vi.fn()
  const host = document.createElement('div')
  const app = createApp(() => h(BulkEditFieldCard, {
    field: {key: 'views', kind: 'preset', type: 'number', name: 'Views'},
    previewItems: [{views: 10}, {views: 2}, {views: 0}],
    selectedTotal: 3,
    allModes: [0, 1, 2].map(type => ({type, label: String(type), icon: '', color: ''})),
    editType: editType.value,
    expanded: expanded.value,
    onToggle: () => { expanded.value = !expanded.value },
    onSetMode: setMode,
  }))
  app.mount(host)
  try {
    expect(host.textContent).toContain('0–10')
    expect(host.querySelector('.bulk-row__tabs')).toBeNull()
    host.querySelector('button')!.click()
    await nextTick()
    expect(Array.from(host.querySelectorAll('.bulk-row__tabs > span'), tab => tab.textContent)).toEqual(['2', '1'])
    expect(host.querySelector('.bulk-summary')?.textContent).toBe('')
    expect(setMode).not.toHaveBeenCalled()
    editType.value = 1
    host.querySelector('button')!.click()
    await nextTick()
    expect(host.querySelector('.bulk-row__tabs')).toBeNull()
    host.querySelector<HTMLElement>('[icon="mdi-undo"]')!.click()
    expect(setMode).toHaveBeenCalledWith(0)
  } finally {
    app.unmount()
  }
})

it('shows rating steps in a separate tab group below the operation tabs', () => {
  const host = document.createElement('div')
  const app = createApp(() => h(BulkEditFieldCard, {
    field: {key: 'rating', type: 'preset-rating', name: 'Rating'},
    allModes: [0, 1, 2, BULK_SHIFT].map(type => ({type, label: String(type), icon: '', color: ''})),
    editType: BULK_SHIFT,
    expanded: true,
    value: 0.5,
  }))
  app.mount(host)
  try {
    const steps = host.querySelectorAll('.bulk-row__body > .bulk-row__shifts > span')
    expect(Array.from(steps, step => step.textContent)).toEqual(['−1', '−0.5', '+0.5', '+1'])
  } finally {
    app.unmount()
  }
})
