import {describe, expect, it} from 'vitest'
import {canOfferSeparatePlayerFromHtmlError} from './playerSeparateWindowOffer'

describe('canOfferSeparatePlayerFromHtmlError', () => {
  const ready = {
    canOpenSeparatePlayer: true,
    isPlayerWindow: false,
    isAudioMode: false,
    fileExists: true,
    playbackError: true,
  }

  it('offers the separate mpv window for HTML codec failures in Electron', () => {
    expect(canOfferSeparatePlayerFromHtmlError(ready)).toBe(true)
  })

  it('hides the offer outside Electron, in the mpv window, for audio, missing files or success', () => {
    expect(canOfferSeparatePlayerFromHtmlError({...ready, canOpenSeparatePlayer: false})).toBe(false)
    expect(canOfferSeparatePlayerFromHtmlError({...ready, isPlayerWindow: true})).toBe(false)
    expect(canOfferSeparatePlayerFromHtmlError({...ready, isAudioMode: true})).toBe(false)
    expect(canOfferSeparatePlayerFromHtmlError({...ready, fileExists: false})).toBe(false)
    expect(canOfferSeparatePlayerFromHtmlError({...ready, playbackError: false})).toBe(false)
  })
})
