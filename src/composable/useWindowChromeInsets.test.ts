import {describe, it, expect} from 'vitest'
import {
  dialogHeaderNeedsTrafficLightsInset,
  dialogHeaderNeedsWinCaptionInset,
  winCaptionVisible,
} from '@/composable/useWindowChromeInsets'

describe('winCaptionVisible', () => {
  it('reserves the top-right corner for Windows caption buttons', () => {
    expect(winCaptionVisible({winElectronUi: true, fullscreen: false})).toBe(true)
  })

  it('frees the corner in native fullscreen, where caption buttons hide', () => {
    expect(winCaptionVisible({winElectronUi: true, fullscreen: true})).toBe(false)
  })

  it('never applies without Windows custom chrome', () => {
    expect(winCaptionVisible({winElectronUi: false, fullscreen: false})).toBe(false)
  })
})

describe('dialogHeaderNeedsTrafficLightsInset', () => {
  const overlapping = {
    trafficLightsVisible: true,
    headerTop: 0,
    headerLeft: 0,
  }

  it('pads when the header overlaps the traffic-light corner', () => {
    expect(dialogHeaderNeedsTrafficLightsInset(overlapping)).toBe(true)
  })

  it('skips when traffic lights are hidden', () => {
    expect(dialogHeaderNeedsTrafficLightsInset({...overlapping, trafficLightsVisible: false})).toBe(false)
  })

  it('skips when the header is below the title-bar band', () => {
    expect(dialogHeaderNeedsTrafficLightsInset({...overlapping, headerTop: 48})).toBe(false)
  })

  it('skips when the header is clear of the left traffic zone', () => {
    expect(dialogHeaderNeedsTrafficLightsInset({...overlapping, headerLeft: 90})).toBe(false)
  })
})

describe('dialogHeaderNeedsWinCaptionInset', () => {
  const overlapping = {
    winCaptionVisible: true,
    headerTop: 0,
    headerRight: 1280,
    windowWidth: 1280,
  }

  it('pads when the header overlaps the caption corner', () => {
    expect(dialogHeaderNeedsWinCaptionInset(overlapping)).toBe(true)
  })

  it('skips when caption buttons are hidden', () => {
    expect(dialogHeaderNeedsWinCaptionInset({...overlapping, winCaptionVisible: false})).toBe(false)
  })

  it('skips when the header is below the title-bar band', () => {
    expect(dialogHeaderNeedsWinCaptionInset({...overlapping, headerTop: 48})).toBe(false)
  })

  it('skips when the header is clear of the right caption zone', () => {
    expect(dialogHeaderNeedsWinCaptionInset({
      ...overlapping,
      headerRight: 1280 - 170,
    })).toBe(false)
  })
})
