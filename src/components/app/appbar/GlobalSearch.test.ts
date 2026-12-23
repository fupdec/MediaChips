import {readFileSync} from 'node:fs'
import path from 'node:path'
import {describe, expect, it} from 'vitest'

describe('global search overlay coordination', () => {
  it('dismisses notifications before opening either palette mode', () => {
    const source = readFileSync(path.join(__dirname, 'GlobalSearch.vue'), 'utf8')
    const openInMode = source.slice(source.indexOf('function openInMode('), source.indexOf('function showSearch('))
    const closeNotifications = openInMode.indexOf('useNotificationsStore().show = false')
    expect(closeNotifications).toBeGreaterThanOrEqual(0)
    expect(closeNotifications).toBeLessThan(openInMode.indexOf('dialog.value = true'))
    expect(source).toContain("openInMode('search')")
    expect(source).toContain("openInMode('commands')")
  })
})
