import {expect, it} from 'vitest'
import type {MediaCopy} from '@shared/mediaCopies'
import {mediaFileGroups} from './mediaFileGroups'

const main: MediaCopy = {id: 'a', path: '/a', provider: 'local', availability: 'available',
  verified: true, verifiedAt: null, primary: true}
const backup = {...main, id: 'b', path: '/b', primary: false}

it('shows one file without a copies heading', () => {
  expect(mediaFileGroups([main])).toEqual([{title: '', files: [main]}])
})

it('keeps the main file first and out of the copy count', () => {
  expect(mediaFileGroups([backup, main])).toEqual([
    {title: '', files: [main]}, {title: 'copies.title', files: [backup]},
  ])
})

it('keeps a flat list in the standalone dialog or without a known main file', () => {
  expect(mediaFileGroups([backup, main], true)).toEqual([{title: '', files: [backup, main]}])
  const files = [backup, {...main, primary: undefined}]
  expect(mediaFileGroups(files)).toEqual([{title: '', files}])
})
