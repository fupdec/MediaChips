import {describe, expect, it} from 'vitest'
import {collapseBreadcrumbs} from './collapseBreadcrumbs'

const crumbs = (...names: string[]) => names.map((name, index) => ({
  path: `/${names.slice(0, index + 1).join('/')}`,
  name,
}))

describe('collapseBreadcrumbs', () => {
  it('returns all crumbs when under the visible limit', () => {
    const items = crumbs('NAS', 'media', 'shows')
    expect(collapseBreadcrumbs(items)).toEqual([
      {kind: 'crumb', crumb: items[0], index: 0},
      {kind: 'crumb', crumb: items[1], index: 1},
      {kind: 'crumb', crumb: items[2], index: 2},
    ])
  })

  it('collapses the middle of a long NAS path', () => {
    const items = crumbs('NAS', 'share', 'video', 'shows', '2024', 'season-1')
    const collapsed = collapseBreadcrumbs(items, {maxVisible: 4, keepStart: 1, keepEnd: 2})

    expect(collapsed).toEqual([
      {kind: 'crumb', crumb: items[0], index: 0},
      {kind: 'ellipsis', hidden: [items[1], items[2], items[3]]},
      {kind: 'crumb', crumb: items[4], index: 4},
      {kind: 'crumb', crumb: items[5], index: 5},
    ])
  })

  it('still collapses when the visible budget is tight', () => {
    const items = crumbs('a', 'b', 'c')
    expect(collapseBreadcrumbs(items, {maxVisible: 2, keepStart: 1, keepEnd: 2})).toEqual([
      {kind: 'crumb', crumb: items[0], index: 0},
      {kind: 'ellipsis', hidden: [items[1]]},
      {kind: 'crumb', crumb: items[2], index: 2},
    ])
  })
})
