import {expect, it} from 'vitest'
import {planDuplicateDeletions, removeDeletedDuplicates, type DuplicateEntry} from './duplicateDeletionPlan'

const pair = (path: string, existing: string, id?: number): DuplicateEntry =>
  ({path, duplicate: {path: existing, id, parameter: 'oshash', reason: 'duplicate'}})

it('deletes nothing when both copies belong to cards', () => {
  const entries = [pair('/a', '/b', 2), pair('/b', '/a', 1)]
  expect(planDuplicateDeletions(entries, 'incoming')).toEqual([])
  expect(planDuplicateDeletions(entries, 'existing')).toEqual([])
})

it('never plans both sides of copies listed in both directions', () => {
  expect(planDuplicateDeletions([pair('/a', '/b'), pair('/b', '/a')], 'incoming')).toEqual([])
})

it('deletes each incoming file once and keeps the library file', () => {
  const entries = [pair('/new', '/lib', 1), pair('/new2', '/lib', 1), pair('/new2', '/new')]
  expect(planDuplicateDeletions(entries, 'incoming')).toEqual([
    {path: '/new', keepPath: '/lib'}, {path: '/new2', keepPath: '/lib'},
  ])
})

it('replaces a library file with one incoming copy', () => {
  const entries = [pair('/new', '/lib', 1), pair('/new2', '/lib', 1), pair('/x', '/y')]
  expect(planDuplicateDeletions(entries, 'existing')).toEqual([{path: '/lib', keepPath: '/new', mediaId: 1}])
})

it('leaves files alone that are already in the library or were moved', () => {
  const entries: DuplicateEntry[] = [
    {path: '/lib', duplicate: {path: '/lib', id: 1, parameter: 'path'}},
    pair('/lib', '/other', 2),
    {path: '/moved', duplicate: {path: '/old', id: 3, parameter: 'oshash', reason: 'moved'}},
  ]
  expect(planDuplicateDeletions(entries, 'incoming')).toEqual([])
})

it('drops deleted files from the list and points the rest to the copy that stayed', () => {
  const entries = [pair('/new', '/lib', 1), pair('/new2', '/lib', 1), pair('/x', '/y')]
  expect(removeDeletedDuplicates(entries, [{path: '/lib', keepPath: '/new', mediaId: 1}]))
    .toEqual([pair('/new2', '/new', 1), pair('/x', '/y')])
  expect(removeDeletedDuplicates(entries, [{path: '/new', keepPath: '/lib'}]))
    .toEqual([pair('/new2', '/lib', 1), pair('/x', '/y')])
})
