import {expect, it} from 'vitest'
import {
  availableEnhanceSteps, defaultEnhanceSelection, enhanceDownloads, selectedEnhanceSteps,
} from './mediaAddingEnhance'

const video = {video: true, remote: false, sceneScrape: true}

it('offers only what the added files support', () => {
  expect(availableEnhanceSteps(video)).toEqual(
    ['pathTags', 'grids', 'faces', 'clip', 'chapters', 'neighborTags', 'scrape', 'organize'])
  expect(availableEnhanceSteps({...video, sceneScrape: false})).not.toContain('scrape')
  expect(availableEnhanceSteps({...video, video: false})).toEqual(['pathTags', 'organize'])
  expect(availableEnhanceSteps({...video, remote: true})).toEqual(['pathTags'])
})

it('neither moves files nor creates people by default', () => {
  const selection = defaultEnhanceSelection()
  expect(selectedEnhanceSteps(selection, availableEnhanceSteps(video))).toEqual(['pathTags', 'grids', 'clip'])
  expect(selection.blindFaceTags).toBe(false)
})

it('ignores a selected step the files do not support', () => {
  const selection = {...defaultEnhanceSelection(), faces: true}
  expect(selectedEnhanceSteps(selection, availableEnhanceSteps({...video, video: false}))).toEqual(['pathTags'])
})

it('counts every missing model of a step', () => {
  expect(enhanceDownloads({faceDetect: true, faceEmbed: true, clip: false})).toEqual({faces: 186, clip: 0})
  expect(enhanceDownloads({faceDetect: false, faceEmbed: true, clip: true})).toEqual({faces: 170, clip: 150})
})
