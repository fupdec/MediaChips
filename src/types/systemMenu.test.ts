import {describe, expect, it} from 'vitest'
import {buildWindowMenu, buildCompactWindowMenu, SYSTEM_MENUS} from '@/types/systemMenu'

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

describe('buildCompactWindowMenu', () => {
  it('keeps every application menu reachable as a submenu', () => {
    const menu = buildCompactWindowMenu(false)
    expect(menu.items.filter(item => item.submenu).map(item => ({
      labelKey: item.labelKey,
      items: item.submenu,
    }))).toEqual(SYSTEM_MENUS.map(({labelKey, items}) => ({labelKey, items})))
  })

  it.each([false, true])('preserves window actions and their enabled state (maximized=%s)', maximized => {
    const menu = buildCompactWindowMenu(maximized)
    expect(menu.items.slice(SYSTEM_MENUS.length + 1)).toEqual(buildWindowMenu(maximized).items)
  })
})
