import {describe, expect, it} from 'vitest'
import {
  VIDEO_UPSCALE_PREVIEW_SECONDS,
  computeUpscaleOutputSize,
  estimateFullUpscaleSeconds,
  estimateTotalFrames,
  isVideoUpscalePreviewSeconds,
  planUpscalePreviewWindow,
  planUpscaleTestFrameTimestamp,
  estimateUpscaleEtaSeconds,
  formatFrameRate,
  isUpscaleOutputTooLarge,
  parseFrameRate,
  planUpscaleBatchFrames,
  resolveUpscaleCatalogKey,
  upscaledFileStem,
} from './videoUpscale'

describe('resolveUpscaleCatalogKey', () => {
  it('maps Fast and Quality to their catalog models', () => {
    expect(resolveUpscaleCatalogKey({mode: 'fast'})).toBe('general_v3')
    expect(resolveUpscaleCatalogKey({mode: 'quality', catalogModel: 'remacri'})).toBe('hfa2k')
  })

  it('uses the chosen catalog model and leaves custom files to the custom folder', () => {
    expect(resolveUpscaleCatalogKey({mode: 'catalog', catalogModel: 'nomos8k_sc'})).toBe('nomos8k_sc')
    expect(resolveUpscaleCatalogKey({mode: 'custom', catalogModel: 'nomos8k_sc'})).toBeNull()
  })
})

describe('computeUpscaleOutputSize', () => {
  it('multiplies and keeps dimensions even', () => {
    expect(computeUpscaleOutputSize(512, 384, 2)).toEqual({width: 1024, height: 768})
    expect(computeUpscaleOutputSize(321, 241, 3)).toEqual({width: 964, height: 724})
  })
})

describe('isUpscaleOutputTooLarge', () => {
  it('allows 8K in either orientation and rejects beyond it', () => {
    expect(isUpscaleOutputTooLarge({width: 7680, height: 4320})).toBe(false)
    expect(isUpscaleOutputTooLarge({width: 4320, height: 7680})).toBe(false)
    expect(isUpscaleOutputTooLarge({width: 7682, height: 4320})).toBe(true)
  })
})

describe('parseFrameRate', () => {
  it('parses fractions and decimals', () => {
    expect(parseFrameRate('30000/1001')).toEqual({num: 30000, den: 1001, fps: 30000 / 1001})
    expect(parseFrameRate('25')).toEqual({num: 25, den: 1, fps: 25})
  })

  it('rejects empty and zero rates', () => {
    expect(parseFrameRate('0/0')).toBeNull()
    expect(parseFrameRate('')).toBeNull()
    expect(parseFrameRate(undefined)).toBeNull()
  })

  it('formats for ffmpeg', () => {
    expect(formatFrameRate({num: 30000, den: 1001, fps: 29.97})).toBe('30000/1001')
    expect(formatFrameRate({num: 25, den: 1, fps: 25})).toBe('25')
  })
})

describe('planUpscaleBatchFrames', () => {
  it('shrinks batches for large frames and clamps the range', () => {
    expect(planUpscaleBatchFrames(1024, 768)).toBe(240)
    expect(planUpscaleBatchFrames(3840, 2160)).toBe(64)
    expect(planUpscaleBatchFrames(7680, 4320)).toBe(16)
    expect(planUpscaleBatchFrames(100_000, 100_000)).toBe(8)
  })
})

describe('estimateTotalFrames', () => {
  it('prefers the counted frames, then duration × fps', () => {
    expect(estimateTotalFrames('1200', 50, 25)).toBe(1200)
    expect(estimateTotalFrames(undefined, 10, 29.97)).toBe(300)
    expect(estimateTotalFrames(undefined, 0, 25)).toBe(0)
  })
})

describe('upscaledFileStem / eta', () => {
  it('names the result after the source', () => {
    expect(upscaledFileStem('old tape', 2)).toBe('old tape_AI_x2')
  })

  it('projects the remaining time from the observed speed', () => {
    expect(estimateUpscaleEtaSeconds(10, 30, 5000)).toBe(10)
    expect(estimateUpscaleEtaSeconds(0, 30, 5000)).toBeUndefined()
  })

  it('marks trial exports with their length', () => {
    expect(upscaledFileStem('old tape', 4, 5)).toBe('old tape_AI_x4_preview_5s')
  })
})

describe('trial export', () => {
  it('accepts only the offered lengths', () => {
    expect(VIDEO_UPSCALE_PREVIEW_SECONDS).toEqual([1, 2, 5, 30, 60])
    expect(isVideoUpscalePreviewSeconds(30)).toBe(true)
    expect(isVideoUpscalePreviewSeconds(3)).toBe(false)
    expect(isVideoUpscalePreviewSeconds('5')).toBe(false)
  })

  it('takes the window from the middle and never runs past the end', () => {
    expect(planUpscalePreviewWindow(100, 5)).toEqual({startSeconds: 47.5, durationSeconds: 5})
    expect(planUpscalePreviewWindow(3, 30)).toEqual({startSeconds: 0, durationSeconds: 3})
    expect(planUpscalePreviewWindow(0, 2)).toEqual({startSeconds: 0, durationSeconds: 2})
  })

  it('scales the measured trial time to the whole video', () => {
    expect(estimateFullUpscaleSeconds(20_000, 5, 600)).toBe(2400)
    expect(estimateFullUpscaleSeconds(6_000, 30, 3)).toBe(6)
    expect(estimateFullUpscaleSeconds(0, 5, 600)).toBeUndefined()
    expect(estimateFullUpscaleSeconds(20_000, 5, 0)).toBeUndefined()
  })

  it('picks a test frame timestamp clamped within the video duration', () => {
    expect(planUpscaleTestFrameTimestamp(100)).toBe(50)
    expect(planUpscaleTestFrameTimestamp(100, 0.25)).toBe(25)
    expect(planUpscaleTestFrameTimestamp(100, 1)).toBe(99.9)
    expect(planUpscaleTestFrameTimestamp(100, -0.5)).toBe(0)
    expect(planUpscaleTestFrameTimestamp(0, 0.5)).toBe(0)
  })
})
