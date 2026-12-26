import {describe, expect, it} from 'vitest'
import {
  buildQuickFilterRows,
  emptyQuickFilter,
  isQuickFilterActive,
  quickFiltersBlockedByOr,
  removeQuickCondition,
  resolveRequestFilters,
} from './quickFilters'
import {getFilterObject} from '@/services/formatUtils'

const row = (param: string) => getFilterObject({param, type: 'number', cond: '>', val: 1, active: true})
const brief = (rows: ReturnType<typeof buildQuickFilterRows>) => rows.map((r) => [r.param, r.cond, r.val])

describe('quick filters', () => {
  it('is inactive when empty', () => {
    expect(isQuickFilterActive(emptyQuickFilter())).toBe(false)
    expect(isQuickFilterActive({...emptyQuickFilter(), text: '  '})).toBe(false)
  })

  it('builds a path or name text row for media and always a name row for tags', () => {
    const [path] = buildQuickFilterRows({...emptyQuickFilter(), text: ' trip '})
    expect(path).toMatchObject({param: 'path', type: 'string', cond: 'includes', val: 'trip'})
    const [name] = buildQuickFilterRows({...emptyQuickFilter(), text: 'trip', scope: 'name'})
    expect(name.param).toBe('name')
    const [tag] = buildQuickFilterRows({...emptyQuickFilter(), text: 'trip'}, 'tag')
    expect(tag.param).toBe('name')
  })

  it('builds duration bounds in seconds', () => {
    const rows = buildQuickFilterRows({...emptyQuickFilter(), durationMin: 60, durationMax: 600})
    expect(brief(rows)).toEqual([['duration', '>=', 60], ['duration', '<=', 600]])
    expect(buildQuickFilterRows({...emptyQuickFilter(), durationMin: 0})).toEqual([])
  })

  it('builds rating, favorite, unwatched and added-date rows', () => {
    const rows = buildQuickFilterRows(
      {...emptyQuickFilter(), ratingMin: 4, favorite: true, unwatched: true, addedDays: 7},
      'media',
      new Date(2026, 10, 28),
    )
    expect(brief(rows)).toEqual([
      ['rating', '>=', 4],
      ['favorite', '=', true],
      ['createdAt', '>=', '2026-11-21'],
      ['views', '<=', 0],
    ])
  })

  it('leaves media-only conditions out for tags', () => {
    const quick = {...emptyQuickFilter(), unwatched: true, durationMin: 60, ratingMin: 3}
    expect(brief(buildQuickFilterRows(quick, 'tag'))).toEqual([['rating', '>=', 3]])
    expect(isQuickFilterActive({...emptyQuickFilter(), unwatched: true}, 'tag')).toBe(false)
  })

  it('appends rows and forces AND', () => {
    const base = [row('rating')]
    const quick = {...emptyQuickFilter(), text: 'x'}
    const result = resolveRequestFilters({type: 'media', filters: base, filtersJoin: 'or', quick})
    expect(result.filtersJoin).toBe('and')
    expect(result.filters).toHaveLength(2)
    expect(resolveRequestFilters({type: 'tag', filters: [], filtersJoin: 'and', quick}).filters).toHaveLength(1)
  })

  it('ignores quick filters for other lists and when OR needs several rows', () => {
    const quick = {...emptyQuickFilter(), text: 'x'}
    const two = [row('rating'), row('views')]
    expect(resolveRequestFilters({type: 'playlist', filters: two, filtersJoin: 'and', quick}).filters).toBe(two)
    expect(quickFiltersBlockedByOr(two, 'or')).toBe(true)
    const blocked = resolveRequestFilters({type: 'media', filters: two, filtersJoin: 'or', quick})
    expect(blocked.filters).toBe(two)
    expect(blocked.filtersJoin).toBe('or')
  })
})

it('removes only the selected condition, including either duration bound', () => {
  const quick = {...emptyQuickFilter(), text: '12', durationMin: 4, durationMax: 20,
    favorite: true, unwatched: true, ratingMin: 3, addedDays: 7}
  const rows = buildQuickFilterRows(quick)
  for (const selected of rows) {
    const next = removeQuickCondition(quick, selected)
    expect(brief(buildQuickFilterRows(next))).toEqual(brief(rows.filter(row => row !== selected)))
  }
})
