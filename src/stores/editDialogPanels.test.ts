import {beforeEach, describe, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {useEditDialogPanelsStore} from './editDialogPanels'
import {useSettingsStore} from './settings'

beforeEach(() => { setActivePinia(createPinia()); localStorage.clear() })

describe('edit dialog accordions', () => {
  it('shares choices between openings and forgets them after a restart', () => {
    const write = vi.spyOn(Storage.prototype, 'setItem')
    const panels = useEditDialogPanelsStore()
    expect(panels.files).toBe(false)
    expect([panels.overview, panels.markers]).toEqual([false, true])
    panels.overview = true
    panels.markers = false
    const reopened = useEditDialogPanelsStore()
    expect([reopened.overview, reopened.markers]).toEqual([true, false])
    expect(useSettingsStore().editingOverviewExpanded).toBe('0')
    expect(write).not.toHaveBeenCalled()
    write.mockRestore()

    setActivePinia(createPinia())
    const restarted = useEditDialogPanelsStore()
    expect([restarted.overview, restarted.markers]).toEqual([false, true])
  })

  it('starts the overview from the setting and follows a later change of it', () => {
    const settings = useSettingsStore()
    settings.editingOverviewExpanded = '1'
    const panels = useEditDialogPanelsStore()
    expect(panels.overview).toBe(true)
    panels.overview = false
    expect(panels.overview).toBe(false)
    settings.editingOverviewExpanded = '0'
    panels.overview = true
    settings.editingOverviewExpanded = '1'
    expect(panels.overview).toBe(true)
  })
})
