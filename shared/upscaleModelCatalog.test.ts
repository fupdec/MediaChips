import {describe, expect, it} from 'vitest'
import {
  UPSCALE_DEFAULT_MODELS,
  UPSCALE_MODEL_CATALOG,
  findUpscaleCatalogModel,
  isUpscaleCatalogKey,
} from './upscaleModelCatalog'
import {detectCustomUpscaleModelScale, isCustomUpscaleModelId} from './upscaleCustomModels'

describe('upscale model catalog', () => {
  it('has unique keys and file names', () => {
    expect(new Set(UPSCALE_MODEL_CATALOG.map((model) => model.key)).size).toBe(UPSCALE_MODEL_CATALOG.length)
    expect(new Set(UPSCALE_MODEL_CATALOG.map((model) => model.file)).size).toBe(UPSCALE_MODEL_CATALOG.length)
  })

  it('points the Fast and Quality modes at catalog models', () => {
    expect(isUpscaleCatalogKey(UPSCALE_DEFAULT_MODELS.fast)).toBe(true)
    expect(isUpscaleCatalogKey(UPSCALE_DEFAULT_MODELS.quality)).toBe(true)
  })

  it('uses safe file names whose scale matches the one the engine is run with', () => {
    for (const model of UPSCALE_MODEL_CATALOG) {
      expect(isCustomUpscaleModelId(model.file), model.file).toBe(true)
      // The engine appends -x<scale> to this one exact name, so it must never be used as a file stem.
      expect(model.file).not.toBe('realesr-animevideov3')
      expect([2, 3, 4]).toContain(model.scale)
      expect(detectCustomUpscaleModelScale(model.file), model.file).toBe(model.scale)
    }
  })

  it('downloads only over https from the files of the same name', () => {
    for (const model of UPSCALE_MODEL_CATALOG) {
      expect(model.paramUrl).toMatch(new RegExp(`^https://raw\\.githubusercontent\\.com/.+/${model.file}\\.param$`))
      expect(model.binUrl).toBe(model.paramUrl.replace(/\.param$/, '.bin'))
      expect(model.binBytes).toBeGreaterThan(100_000)
    }
  })

  it('finds models by key only', () => {
    expect(findUpscaleCatalogModel('hfa2k')?.file).toBe('high-fidelity-4x')
    expect(findUpscaleCatalogModel('high-fidelity-4x')).toBeNull()
    expect(isUpscaleCatalogKey(undefined)).toBe(false)
  })
})
