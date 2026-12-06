import {describe, expect, it} from 'vitest'
import express from 'express'
import {createServer} from 'node:http'
import {createProFeatureMiddleware, proFeatureForRequest} from './proFeatureMiddleware'

describe('Pro API enforcement', () => {
  it.each([
    ['POST', '/api/Media/semanticSearch', 'ai_search'],
    ['POST', '/api/Media/similarByClip', 'ai_search'],
    ['POST', '/api/Task/streamFaceDetection', 'faces'],
    ['POST', '/api/Task/localAiChat', 'ai_assistant'],
    ['POST', '/api/Task/duplicateDb', 'multi_library'],
    ['POST', '/api/nas/import-batch', 'nas_sources'],
    ['GET', '/api/drive/oauth/start', 'cloud_sources'],
    ['POST', '/api/cloud-accounts/a/import', 'cloud_sources'],
    ['PUT', '/api/cloud-accounts/a/configuration', 'cloud_sources'],
    ['POST', '/api/plex/streamImport', 'media_servers'],
    ['POST', '/api/source-catalog/roots/a/refresh', 'nas_sources'],
  ])('protects %s %s', (method, path, feature) => {
    expect(proFeatureForRequest(method, path, {})).toBe(feature)
  })
  it('preserves existing results, cleanup, cancellation and ordinary organization', () => {
    for (const [method, path] of [
      ['GET', '/api/Task/facesForMedia'], ['POST', '/api/Task/assignFacePerformer'],
      ['POST', '/api/Media/merge'], ['GET', '/api/nas/media/1/playable'],
      ['DELETE', '/api/cloud-accounts/a'], ['POST', '/api/cloud-accounts/a/logout'],
      ['POST', '/api/drive/oauth/cancel'], ['GET', '/api/drive/oauth/callback'],
    ]) expect(proFeatureForRequest(method, path, {})).toBeNull()
  })
  it('protects CLIP tag suggestions while preserving existing visual-hash suggestions', () => {
    expect(proFeatureForRequest('POST', '/api/Media/suggestTagsFromSimilar', {method: 'clip'})).toBe('ai_search')
    expect(proFeatureForRequest('POST', '/api/Media/suggestTagsFromSimilar', {method: 'visual'})).toBeNull()
    expect(proFeatureForRequest('POST', '/api/Media/suggestTagsFromSimilar', {})).toBeNull()
  })
  it('gates automatic tagging opt-in and always allows disabling', () => {
    expect(proFeatureForRequest('PUT', '/api/Setting/automaticImageTags', {value: '{"enabled":true,"metaIds":[5]}'})).toBe('ai_search')
    expect(proFeatureForRequest('PUT', '/api/Setting/automaticImageTags', {value: '{"enabled":false}'})).toBeNull()
    expect(proFeatureForRequest('PUT', '/api/Setting/automaticImageTags', {value: 'invalid'})).toBeNull()
  })
  it('checks multiple libraries and auto-merge payloads', () => {
    expect(proFeatureForRequest('POST', '/api/update-config', {databases: [{id: 'a'}]})).toBeNull()
    expect(proFeatureForRequest('POST', '/api/update-config', {databases: [{id: 'a'}, {id: 'b'}]}, ['a', 'b'])).toBeNull()
    expect(proFeatureForRequest('POST', '/api/update-config', {databases: [{id: 'a'}, {id: 'b'}]})).toBe('multi_library')
    expect(proFeatureForRequest('PUT', '/api/Setting/duplicateSimilarityPolicy', {value: JSON.stringify({autoMerge: true, files: 'keep'})})).toBe('duplicate_automerge')
  })
  it('denies a direct API call before its handler and permits Pro', async () => {
    let allowed = false, calls = 0
    const app = express()
    app.use(createProFeatureMiddleware(() => allowed))
    app.post('/api/Task/localAiChat', (_req, res) => { calls++; res.json({ok: true}) })
    const server = createServer(app)
    await new Promise<void>((resolve, reject) => { server.once('error', reject); server.listen(0, '127.0.0.1', resolve) })
    const address = server.address()
    if (!address || typeof address === 'string') throw new Error('Missing test port')
    const url = `http://127.0.0.1:${address.port}/api/Task/localAiChat`
    try {
      const denied = await fetch(url, {method: 'POST', headers: {connection: 'close'}})
      expect(denied.status).toBe(403)
      expect(await denied.json()).toMatchObject({code: 'pro_required', feature: 'ai_assistant'})
      expect(calls).toBe(0)
      allowed = true
      expect((await fetch(url, {method: 'POST', headers: {connection: 'close'}})).status).toBe(200)
      expect(calls).toBe(1)
    } finally {
      server.closeAllConnections()
      await new Promise<void>((resolve, reject) => server.close(error => error ? reject(error) : resolve()))
    }
  })
})
