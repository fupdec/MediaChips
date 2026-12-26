import {expect, it} from 'vitest'
import {splitEmptyPlaylists} from './smartPlaylists'

it('sets empty playlists apart and keeps the order', () => {
  const {filled, empty} = splitEmptyPlaylists([
    {id: 1, name: 'Top Rated', count: 0},
    {id: 2, name: 'Beach', count: 3},
    {id: 3, name: 'Unseen', count: 0},
    {id: 4, name: 'Trips', count: 1},
  ])
  expect(filled.map((playlist) => playlist.id)).toEqual([2, 4])
  expect(empty.map((playlist) => playlist.id)).toEqual([1, 3])
})

it('does not call a playlist empty before it is counted', () => {
  const {filled, empty} = splitEmptyPlaylists([
    {id: 1, name: 'Counting', count: null, countLoading: true},
    {id: 2, name: 'Unknown', count: null},
  ])
  expect(filled).toHaveLength(2)
  expect(empty).toHaveLength(0)
})
