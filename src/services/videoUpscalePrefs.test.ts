import {beforeEach, describe, expect, it} from 'vitest'
import {DEFAULT_VIDEO_UPSCALE_PREFS, loadVideoUpscalePrefs, saveVideoUpscalePrefs} from './videoUpscalePrefs'

beforeEach(() => localStorage.clear())

describe('videoUpscalePrefs', () => {
  it('starts with the defaults', () => {
    expect(loadVideoUpscalePrefs()).toEqual(DEFAULT_VIDEO_UPSCALE_PREFS)
  })

  it('restores the saved choices', () => {
    const prefs = {mode: 'quality', catalogModel: 'nomos8k_sc', customModel: '', scale: 4, codec: 'hevc', destination: '/out', addToLibrary: false, previewSeconds: 30} as const
    saveVideoUpscalePrefs(prefs)
    expect(loadVideoUpscalePrefs()).toEqual(prefs)
  })

  it('keeps a custom model choice and drops custom mode without a usable model name', () => {
    saveVideoUpscalePrefs({...DEFAULT_VIDEO_UPSCALE_PREFS, mode: 'custom', customModel: '4x-UltraSharp'})
    expect(loadVideoUpscalePrefs()).toMatchObject({mode: 'custom', customModel: '4x-UltraSharp'})
    localStorage.setItem('mediachips.videoUpscale.options', JSON.stringify({mode: 'custom', customModel: '../escape'}))
    expect(loadVideoUpscalePrefs()).toMatchObject({mode: 'fast', customModel: ''})
  })

  it('keeps a catalog choice only for a model that is still in the catalog', () => {
    saveVideoUpscalePrefs({...DEFAULT_VIDEO_UPSCALE_PREFS, mode: 'catalog', catalogModel: 'remacri'})
    expect(loadVideoUpscalePrefs()).toMatchObject({mode: 'catalog', catalogModel: 'remacri'})
    localStorage.setItem('mediachips.videoUpscale.options', JSON.stringify({mode: 'catalog', catalogModel: 'gone'}))
    expect(loadVideoUpscalePrefs()).toMatchObject({mode: 'fast', catalogModel: ''})
  })

  it('replaces unknown or damaged values one by one', () => {
    localStorage.setItem('mediachips.videoUpscale.options', JSON.stringify({mode: 'turbo', scale: 8, codec: 'hevc', previewSeconds: 3, addToLibrary: 'yes'}))
    expect(loadVideoUpscalePrefs()).toEqual({...DEFAULT_VIDEO_UPSCALE_PREFS, codec: 'hevc'})
    localStorage.setItem('mediachips.videoUpscale.options', '{bad json')
    expect(loadVideoUpscalePrefs()).toEqual(DEFAULT_VIDEO_UPSCALE_PREFS)
  })
})
