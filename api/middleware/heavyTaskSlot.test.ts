/**
 * @vitest-environment node
 */
import http from 'node:http'
import type {AddressInfo} from 'node:net'
import express from 'express'
import {afterEach, describe, expect, it} from 'vitest'
import {HEAVY_TASK_CLIENT_HEADER} from '../../shared/heavyTaskConflict'
import {findHeavyLeaseConflict, resetHeavyLeasesForTests} from '../services/heavyTaskLeases'
import {isSingleItemRequest, requireHeavyTaskSlot} from './heavyTaskSlot'

const servers: http.Server[] = []

afterEach(async () => {
  resetHeavyLeasesForTests()
  await Promise.all(servers.splice(0).map(server => new Promise<void>(resolve => server.close(() => resolve()))))
})

/** A stream endpoint that stays open until `finish()` is called. */
async function startStreamServer() {
  const app = express()
  app.use(express.json())
  const pending: Array<() => void> = []
  app.post('/stream', requireHeavyTaskSlot(req => isSingleItemRequest(req) ? null : 'videoImages'), (_req, res) => {
    res.write('{"type":"progress"}\n')
    pending.push(() => res.end('{"type":"complete"}\n'))
  })
  const server = http.createServer(app)
  servers.push(server)
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve))
  const {port} = server.address() as AddressInfo
  const post = (clientId: string | null, body: unknown = {}, signal?: AbortSignal) => fetch(`http://127.0.0.1:${port}/stream`, {
    method: 'POST',
    signal,
    headers: {'Content-Type': 'application/json', ...(clientId ? {[HEAVY_TASK_CLIENT_HEADER]: clientId} : {})},
    body: JSON.stringify(body),
  })
  const finishAll = () => { for (const finish of pending.splice(0)) finish() }
  return {post, finishAll}
}

describe('requireHeavyTaskSlot', () => {
  it('answers 409 to another client while a stream runs and frees the slot when it ends', async () => {
    const {post, finishAll} = await startStreamServer()
    const first = await post('tab-a')
    expect(first.status).toBe(200)
    expect(findHeavyLeaseConflict('videoImages', 'tab-b')).toBe('videoImages')

    const second = await post('tab-b')
    expect(second.status).toBe(409)
    expect(await second.json()).toMatchObject({code: 'heavy_task_busy', kind: 'videoImages', blockedBy: 'videoImages'})

    finishAll()
    await first.text()
    await expect.poll(() => findHeavyLeaseConflict('videoImages', 'tab-b')).toBeNull()
  })

  it('frees the slot when the client aborts the stream', async () => {
    const {post} = await startStreamServer()
    const controller = new AbortController()
    const response = await post('tab-a', {}, controller.signal)
    expect(response.status).toBe(200)
    await response.body?.getReader().read()
    expect(findHeavyLeaseConflict('videoImages', 'tab-b')).toBe('videoImages')
    controller.abort()
    await expect.poll(() => findHeavyLeaseConflict('videoImages', 'tab-b')).toBeNull()
  })

  it('lets the same client and single-item runs through', async () => {
    const {post, finishAll} = await startStreamServer()
    const first = await post('tab-a')
    expect((await post('tab-a')).status).toBe(200)
    expect((await post('tab-b', {mediaIds: [7]})).status).toBe(200)
    finishAll()
    await first.text()
  })
})
