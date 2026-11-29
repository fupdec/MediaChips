import {describe, expect, it} from 'vitest'
import {pendingFolderCrumbs} from './pendingFolderCrumbs'

describe('pendingFolderCrumbs', () => {
  it('names the root after the matching network connection', () => {
    const crumbs = pendingFolderCrumbs('remote://nas/abc/pron/%23best', [
      {path: 'remote://nas/abc/', name: 'NAS'},
    ])
    expect(crumbs.map(c => c.name)).toEqual(['NAS', 'pron', '#best'])
    expect(crumbs[2].path).toBe('remote://nas/abc/pron/%23best')
  })

  it('prefers the longest matching root', () => {
    const crumbs = pendingFolderCrumbs('/mnt/a/b/c', [
      {path: '/mnt', name: 'Mnt'},
      {path: '/mnt/a', name: 'A'},
    ])
    expect(crumbs.map(c => c.name)).toEqual(['A', 'b', 'c'])
  })

  it('shows only the folder name without a known root', () => {
    expect(pendingFolderCrumbs('/x/y', []).map(c => c.name)).toEqual(['y'])
  })
})
