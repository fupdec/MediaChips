import {describe, expect, it} from 'vitest'
import {
  computeUpscaleOutputSize,
  estimateTotalFrames,
  estimateUpscaleEtaSeconds,
  formatFrameRate,
  isUpscaleOutputTooLarge,
  parseFrameRate,
  planUpscaleBatchFrames,
  resolveRealesrganModel,
  upscaledFileStem,
} from './videoUpscale'

describe('resolveRealesrganModel', () => {
  it('uses the video model at the requested scale in fast mode', () => {
    expect(resolveRealesrganModel('fast', 2)).toEqual({model: 'realesr-animevideov3', modelScale: 2})
    expect(resolveRealesrganModel('fast', 3)).toEqual({model: 'realesr-animevideov3', modelScale: 3})
  })

  it('always runs x4plus at 4x because other scales scramble tiles', () => {
    expect(resolveRealesrganModel('quality', 2)).toEqual({model: 'realesrgan-x4plus', modelScale: 4})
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
})
