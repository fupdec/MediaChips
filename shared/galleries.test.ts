import {describe, expect, it} from 'vitest'
import {galleryFolderChain, galleryLocationOf, galleryTitleOf, groupImagesIntoGalleries} from './galleries'

describe('galleryLocationOf', () => {
  it('uses the zip for virtual zip entries and the folder otherwise', () => {
    expect(galleryLocationOf('/pics/Alice.zip!/001.jpg')).toEqual({path: '/pics/Alice.zip', kind: 'zip'})
    expect(galleryLocationOf('C:\\pics\\Alice\\001.jpg')).toEqual({path: 'C:/pics/Alice', kind: 'folder'})
    expect(galleryLocationOf('001.jpg')).toBeNull()
  })
})

describe('galleryFolderChain', () => {
  it('lists the folder and its ancestors, nearest first', () => {
    expect(galleryFolderChain('/pics/a/b')).toEqual(['/pics/a/b', '/pics/a', '/pics'])
    expect(galleryFolderChain('C:\\pics\\a\\')).toEqual(['C:/pics/a', 'C:/pics', 'C:'])
    expect(galleryFolderChain('')).toEqual([])
  })
})

describe('galleryTitleOf', () => {
  it('names a folder by its name and a zip without its extension', () => {
    expect(galleryTitleOf({path: '/pics/Beach day', kind: 'folder'})).toBe('Beach day')
    expect(galleryTitleOf({path: '/pics/Beach day.zip', kind: 'zip'})).toBe('Beach day')
  })
})

describe('groupImagesIntoGalleries', () => {
  it('groups by container, orders images naturally and drops tiny groups', () => {
    const groups = groupImagesIntoGalleries([
      {id: 1, path: '/a/img10.jpg'},
      {id: 2, path: '/a/img2.jpg'},
      {id: 3, path: '/b/lonely.jpg'},
      {id: 4, path: '/c/set.zip!/02.jpg'},
      {id: 5, path: '/c/set.zip!/01.jpg'},
    ])

    expect(groups).toEqual([
      {path: '/a', kind: 'folder', title: 'a', mediaIds: [2, 1]},
      {path: '/c/set.zip', kind: 'zip', title: 'set', mediaIds: [5, 4]},
    ])
  })

  it('honours a custom minimum', () => {
    expect(groupImagesIntoGalleries([{id: 1, path: '/b/one.jpg'}], 1)).toHaveLength(1)
  })
})
