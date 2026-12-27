/** @vitest-environment node */
import {describe, expect, it} from 'vitest'
import {applyXenovaModelEnv, missingLocalModelError} from './missingLocalModel'

describe('missingLocalModel', () => {
  it('builds a clear error that asks for consent or a manual install', () => {
    expect(missingLocalModelError('CLIP model').message).toMatch(/CLIP model is not downloaded/)
    expect(missingLocalModelError('CLIP model').message).toMatch(/install the model files manually/)
  })

  it('keeps Transformers.js remote downloads off unless explicitly allowed', () => {
    const env: {allowRemoteModels?: boolean; allowLocalModels?: boolean; cacheDir?: string; localModelPath?: string} = {}
    applyXenovaModelEnv(env, {cacheDir: '/cache', localModelPath: '/local', allowRemote: false})
    expect(env).toEqual({
      cacheDir: '/cache',
      localModelPath: '/local',
      allowLocalModels: true,
      allowRemoteModels: false,
    })

    applyXenovaModelEnv(env, {cacheDir: '/cache', localModelPath: '/cache', allowRemote: true})
    expect(env.allowRemoteModels).toBe(true)
  })
})
