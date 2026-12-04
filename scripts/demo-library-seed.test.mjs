import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {fileURLToPath} from 'node:url'
import {describe, expect, it} from 'vitest'
import {fileStem, listImportFiles, mediaTypeForFile, planDemoSeed, readDemoSeed} from './demo-library-seed.mjs'

const seed = {
  version: 1,
  tags: {Sea: '#039be5', Beach: '#f9a825', Boats: '#0277bd'},
  media: {
    'clip-1': {tags: ['Sea'], rating: 5, favorite: true, marks: [{at: 0.5, tag: 'Boats'}, {at: 1.5, tag: 'Sea'}]},
    'photo-2': {tags: ['Beach']},
  },
}

describe('fileStem', () => {
  it('drops folders and the last extension', () => {
    expect(fileStem('/m/samples/clip-1.mp4')).toBe('clip-1')
    expect(fileStem('C:\\m\\photo.final.jpg')).toBe('photo.final')
    expect(fileStem('/m/324234234')).toBe('324234234')
  })
})

describe('planDemoSeed', () => {
  it('matches files by name, places markers by duration and skips the rest', () => {
    const plan = planDemoSeed(seed, [
      {id: 1, path: '/m/samples/clip-1.mp4', duration: 20, mediaTypeId: 1},
      {id: 2, path: '/m/samples/photo-2.jpg', mediaTypeId: 2},
      {id: 3, path: '/m/other.mp4', duration: 10, mediaTypeId: 3},
    ])
    expect(plan.items).toEqual([
      {mediaId: 1, tags: ['Sea', 'Boats'], update: {rating: 5, favorite: true}, marks: [{time: 10, tag: 'Boats'}]},
      {mediaId: 2, tags: ['Beach'], update: {}, marks: []},
    ])
    expect(plan.tags.map(tag => tag.name).sort()).toEqual(['Beach', 'Boats', 'Sea'])
    expect(plan.mediaTypeIds).toEqual([1, 2])
  })

  it('places no markers without a duration', () => {
    expect(planDemoSeed(seed, [{id: 1, path: '/clip-1.mp4'}]).items[0].marks).toEqual([])
  })

  it('rejects tags the seed does not define', () => {
    expect(() => planDemoSeed({...seed, media: {a: {tags: ['Nope']}}}, [{id: 1, path: '/a.jpg'}])).toThrow(/Nope/)
  })
})

describe('demo-library-seed.json', () => {
  it('is a valid seed whose entries only use declared tags', () => {
    const file = path.join(path.dirname(fileURLToPath(import.meta.url)), 'demo-library-seed.json')
    const real = readDemoSeed(file)
    const rows = Object.keys(real.media).map((stem, index) => ({id: index + 1, path: `/s/${stem}.mp4`, duration: 30}))
    const plan = planDemoSeed(real, rows)
    expect(plan.items).toHaveLength(rows.length)
    for (const item of plan.items) {
      expect(item.tags.length).toBeGreaterThan(0)
      if (item.update.rating) expect(item.update.rating).toBeGreaterThanOrEqual(1)
      if (item.update.rating) expect(item.update.rating).toBeLessThanOrEqual(5)
    }
  })
})

describe('mediaTypeForFile', () => {
  const types = [{id: 1, extensions: 'mp4,mov'}, {id: 2, extensions: 'jpg, png'}]
  it('picks the type by extension', () => {
    expect(mediaTypeForFile(types, '/a/clip.MP4')?.id).toBe(1)
    expect(mediaTypeForFile(types, '/a/pic.png')?.id).toBe(2)
    expect(mediaTypeForFile(types, '/a/notes.txt')).toBeNull()
    expect(mediaTypeForFile(types, '/a/noext')).toBeNull()
  })
})

describe('listImportFiles', () => {
  it('lists new files recursively and skips hidden and known ones', () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'demo-import-'))
    try {
      fs.mkdirSync(path.join(dir, 'sub'))
      for (const name of ['a.mp4', 'b.mp4', '.DS_Store', 'sub/c.jpg']) fs.writeFileSync(path.join(dir, name), '')
      expect(listImportFiles([dir, path.join(dir, 'missing')], [path.join(dir, 'b.mp4')]))
        .toEqual([path.join(dir, 'a.mp4'), path.join(dir, 'sub', 'c.jpg')])
    } finally {
      fs.rmSync(dir, {recursive: true, force: true})
    }
  })
})
