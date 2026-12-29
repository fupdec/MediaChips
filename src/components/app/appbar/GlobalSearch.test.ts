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

  it('keeps Enter and a result click on the existing open path', () => {
    const source = readFileSync(path.join(__dirname, 'GlobalSearch.vue'), 'utf8')
    expect(source).toContain('function showMediaInLibrary(')
    expect(source).toContain('beginLibraryReveal(id, typeId)')
    const openSelected = source.slice(source.indexOf('function openSelectedResult('), source.indexOf('function scrollSelectedIntoView('))
    expect(openSelected).toContain('openMedia(row.item as GlobalSearchMedia, row.group.mediaTypeId)')
    expect(openSelected).not.toContain('showMediaInLibrary')
  })

  it('tries a similar name last, after the keyboard layouts, and pages with that name', () => {
    const source = readFileSync(path.join(__dirname, 'GlobalSearch.vue'), 'utf8')
    const search = source.slice(source.indexOf('async function search()'), source.indexOf('const runSearch = debounce('))
    const layouts = search.indexOf('keyboardLayoutAlternatives(')
    const similar = search.indexOf('fetchResults(similar)')
    expect(layouts).toBeGreaterThan(0)
    expect(similar).toBeGreaterThan(layouts)
    expect(search.indexOf('mediaSearchQuery = effectiveQuery')).toBeGreaterThan(similar)
  })
})
