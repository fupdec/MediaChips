import {describe, expect, it} from 'vitest'
import {historyDate} from './historyDate'

describe('historyDate', () => {
  const value = '2026-09-24T23:14:23.187Z'

  it('formats date fields using the selected locale and local timezone', () => {
    expect(historyDate(value, 'mediaCreatedAt', 'en')).toBe(new Intl.DateTimeFormat('en', {
      year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit',
    }).format(new Date(value)))
    expect(historyDate(value, 'deletedAt', 'ru')).toContain('2026')
  })

  it('leaves date-like user text and invalid dates unchanged', () => {
    expect(historyDate(value, 'name', 'en')).toBeNull()
    expect(historyDate(value, 'value:1', 'en')).toBeNull()
    expect(historyDate('invalid', 'mediaCreatedAt', 'en')).toBeNull()
    expect(historyDate(null, 'mediaCreatedAt', 'en')).toBeNull()
    expect(historyDate(0, 'mediaCreatedAt', 'en')).toBeNull()
  })

  it.each(['cn', 'tw'])('supports the app locale %s', locale => {
    expect(historyDate(value, 'mediaCreatedAt', locale)).toContain('2026')
  })
})
