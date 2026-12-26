import {describe, expect, it} from 'vitest'
import {detectCustomUpscaleModelScale, inspectNcnnParam, isCustomUpscaleModelId, splitCustomUpscaleFileName} from './upscaleCustomModels'

const PARAM = [
  '7767517',
  '999 1782',
  'Input            input.1                  0 1 data',
  'Convolution      Conv_0                   1 1 data 703 0=64',
  'Convolution      Conv_1184                1 1 1894 output 0=3',
].join('\n')

describe('isCustomUpscaleModelId', () => {
  it('accepts usual model names and rejects anything path-like', () => {
    expect(isCustomUpscaleModelId('4x-UltraSharp')).toBe(true)
    expect(isCustomUpscaleModelId('4x_NMKD-Siax_200k')).toBe(true)
    expect(isCustomUpscaleModelId('Remacri (fp16)')).toBe(true)
    expect(isCustomUpscaleModelId('../escape')).toBe(false)
    expect(isCustomUpscaleModelId('a/b')).toBe(false)
    expect(isCustomUpscaleModelId('a\\b')).toBe(false)
    expect(isCustomUpscaleModelId('.hidden')).toBe(false)
    expect(isCustomUpscaleModelId('')).toBe(false)
    expect(isCustomUpscaleModelId('модель')).toBe(false)
  })
})

describe('detectCustomUpscaleModelScale', () => {
  it('reads x2 / 2x from the name and defaults to 4', () => {
    expect(detectCustomUpscaleModelScale('realesr-animevideov3-x2')).toBe(2)
    expect(detectCustomUpscaleModelScale('RealESRGAN_General_x4_v3')).toBe(4)
    expect(detectCustomUpscaleModelScale('2x-AniScale')).toBe(2)
    expect(detectCustomUpscaleModelScale('4xNomos8kSC')).toBe(4)
    expect(detectCustomUpscaleModelScale('high-fidelity-3x')).toBe(3)
    expect(detectCustomUpscaleModelScale('Remacri')).toBe(4)
  })

  it('rejects scales the ncnn-vulkan binary cannot run', () => {
    expect(detectCustomUpscaleModelScale('1x_DeJpeg')).toBeNull()
    expect(detectCustomUpscaleModelScale('8x_NMKD-Typescale_175k')).toBeNull()
  })
})

describe('inspectNcnnParam', () => {
  it('accepts graphs with a data input and an output blob', () => {
    expect(inspectNcnnParam(PARAM)).toEqual({ok: true})
  })

  it('rejects other files and incompatible graphs', () => {
    expect(inspectNcnnParam('PK\u0003\u0004 not a param')).toEqual({ok: false, problem: 'format'})
    expect(inspectNcnnParam(PARAM.replace(/output/, 'out0'))).toEqual({ok: false, problem: 'blobs'})
    expect(inspectNcnnParam(PARAM.replace(/0 1 data/, '0 1 in0'))).toEqual({ok: false, problem: 'blobs'})
  })
})

describe('splitCustomUpscaleFileName', () => {
  it('splits supported files and ignores the rest', () => {
    expect(splitCustomUpscaleFileName('4x-UltraSharp.PARAM')).toEqual({id: '4x-UltraSharp', extension: '.param'})
    expect(splitCustomUpscaleFileName('pack.zip')).toEqual({id: 'pack', extension: '.zip'})
    expect(splitCustomUpscaleFileName('model.pth')).toBeNull()
    expect(splitCustomUpscaleFileName('.bin')).toBeNull()
  })
})
