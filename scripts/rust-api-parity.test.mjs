import assert from 'node:assert/strict'
import {test} from 'node:test'
import {
  compareRustApiParity,
  joinApiPath,
  normalizeApiPath,
} from './rust-api-parity.mjs'

test('normalizeApiPath collapses Express and Axum params', () => {
  assert.equal(normalizeApiPath('/api/Media/:id/copies'), '/api/Media/{}/copies')
  assert.equal(normalizeApiPath('/api/Media/{id}/copies/playable'), '/api/Media/{}/copies/playable')
  assert.equal(normalizeApiPath('/api/cloud-accounts/media/{mediaId}/stream/'), '/api/cloud-accounts/media/{}/stream')
  assert.equal(normalizeApiPath('/api/source-catalog/{*rest}'), '/api/source-catalog/{}')
})

test('joinApiPath mounts nested routers like MediaCopies', () => {
  assert.equal(joinApiPath('/api/Media', '/:id/copies'), '/api/Media/{}/copies')
  assert.equal(joinApiPath('/api/Media/{}/copies', '/'), '/api/Media/{}/copies')
  assert.equal(joinApiPath('/api/Media/{}/copies', '/preferred'), '/api/Media/{}/copies/preferred')
  assert.equal(joinApiPath('/api/Media/{}/copies', '/:copyId'), '/api/Media/{}/copies/{}')
})

test('live inventory flags MediaCopies hole and keeps bulk detach matched', () => {
  const result = compareRustApiParity()
  assert.ok(result.nodeCount > 100, `expected many Node paths, got ${result.nodeCount}`)
  assert.ok(result.rustCount > 100, `expected many Rust paths, got ${result.rustCount}`)

  const copies = [
    '/api/Media/{}/copies',
    '/api/Media/{}/copies/preferred',
    '/api/Media/{}/copies/local',
    '/api/Media/{}/copies/{}',
    '/api/Media/{}/copies/playable',
    '/api/Media/{}/copies/stream',
  ]
  for (const path of copies) {
    assert.ok(result.missing.includes(path), `expected missing ${path}`)
    assert.ok(!result.matched.includes(path), `MediaCopies path should not match yet: ${path}`)
  }

  assert.ok(result.matched.includes('/api/Media/copies-bulk/detach/preview'))
  assert.ok(result.matched.includes('/api/Media/copies-bulk/detach/apply'))
  assert.ok(result.matched.includes('/api/Task/importModel'))
})
