import {describe, expect, it} from 'vitest'
import {buildWindowMenu} from '@/types/systemMenu'

function item(maximized: boolean, labelKey: string) {
  return buildWindowMenu(maximized).items.find(entry => entry.labelKey === labelKey)
}

describe('buildWindowMenu', () => {
  it('enables Maximize and disables Restore for a normal window', () => {
    expect(item(false, 'systemBar.restore_window')?.disabled).toBe(true)
    expect(item(false, 'systemBar.maximize')?.disabled).toBe(false)
  })

  it('enables Restore and disables Maximize for a maximized window', () => {
    expect(item(true, 'systemBar.restore_window')?.disabled).toBe(false)
    expect(item(true, 'systemBar.maximize')?.disabled).toBe(true)
  })

  it('always offers Minimize and Close', () => {
    const actions = buildWindowMenu(true).items.map(entry => entry.action)
    expect(actions).toContain('minimizeWindow')
    expect(actions).toContain('closeWindow')
  })
})
