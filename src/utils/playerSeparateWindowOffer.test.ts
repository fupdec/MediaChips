import {describe, expect, it} from 'vitest'
import {canOfferSeparatePlayerFromHtmlError, canOfferSystemPlayerSetting, isUnsupportedFormatFailure} from './playerSeparateWindowOffer'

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

describe('canOfferSystemPlayerSetting', () => {
  const ready = {
    isPlayerWindow: false,
    isAudioMode: false,
    isRemote: false,
    fileExists: true,
    playbackError: true,
  }

  it('offers the setting when a local video fails in the in-app player', () => {
    expect(canOfferSystemPlayerSetting(ready)).toBe(true)
  })

  it.each([
    {isPlayerWindow: true},
    {isAudioMode: true},
    {isRemote: true},
    {fileExists: false},
    {playbackError: false},
  ])('hides the setting for %o', (change) => {
    expect(canOfferSystemPlayerSetting({...ready, ...change})).toBe(false)
  })
})

describe('isUnsupportedFormatFailure', () => {
  it.each([
    [{errorCode: 4, codecUnsupported: false, isRemote: false}, true],
    [{errorCode: 3, codecUnsupported: false, isRemote: true}, true],
    [{errorCode: 4, codecUnsupported: true, isRemote: true}, true],
    [{errorCode: 4, codecUnsupported: false, isRemote: true}, false],
    [{errorCode: 2, codecUnsupported: false, isRemote: false}, false],
    [{errorCode: undefined, codecUnsupported: false, isRemote: false}, false],
  ])('%o -> %s', (input, expected) => {
    expect(isUnsupportedFormatFailure(input)).toBe(expected)
  })
})
