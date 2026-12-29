import {expect, it} from 'vitest'
import {resolveNasMetadataPatch} from './nasPlaybackMetadata'

const opened = {duration: 60.4, width: 1920, height: 1080}

it('corrects only what differs from the opened file', () => {
  expect(resolveNasMetadataPatch({duration: 60, width: 1920, height: 1080}, opened)).toBeNull()
  expect(resolveNasMetadataPatch({duration: 60, width: 1440, height: 1080}, opened)).toEqual({width: 1920, height: 1080})
  expect(resolveNasMetadataPatch({duration: 1, width: 1920, height: 1080}, opened)).toEqual({duration: 60.4})
  expect(resolveNasMetadataPatch({duration: 60, width: 1919, height: 1080}, opened)).toBeNull()
})

it('never stores an unknown size or duration', () => {
  expect(resolveNasMetadataPatch({}, {duration: 60, width: 0, height: 0})).toEqual({duration: 60})
  expect(resolveNasMetadataPatch({}, {...opened, duration: NaN})).toBeNull()
  expect(resolveNasMetadataPatch({}, {...opened, duration: Infinity})).toBeNull()
})
