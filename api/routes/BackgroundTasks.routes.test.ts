/**
 * @vitest-environment node
 */
import http from 'node:http'
import type {AddressInfo} from 'node:net'
import express from 'express'
import {afterEach, describe, expect, it} from 'vitest'
import {HEAVY_TASK_CLIENT_HEADER} from '../../shared/heavyTaskConflict'
import {resetHeavyLeasesForTests} from '../services/heavyTaskLeases'
import type {ApiDb} from '../types/db'
import registerBackgroundTasks from './BackgroundTasks.routes'

const servers: http.Server[] = []

afterEach(async () => {
  resetHeavyLeasesForTests()
  await Promise.all(servers.splice(0).map(server => new Promise<void>(resolve => server.close(() => resolve()))))
})

async function start() {
  const app = express()
  app.use(express.json())
  registerBackgroundTasks(app, {} as ApiDb)
  const server = http.createServer(app)
  servers.push(server)
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve))
  const {port} = server.address() as AddressInfo
  return (clientId: string, method: string, path: string, body?: unknown) => fetch(`http://127.0.0.1:${port}/api/background-tasks${path}`, {
    method,
    headers: {'Content-Type': 'application/json', [HEAVY_TASK_CLIENT_HEADER]: clientId},
    body: body === undefined ? undefined : JSON.stringify(body),
  })
}

describe('heavy task lease routes', () => {
  it('hands out a lease, blocks other clients, shows it to them and frees it on release', async () => {
    const call = await start()
    const acquired = await call('tab-a', 'POST', '/heavy-leases', {kind: 'mediaAdding'})
    expect(acquired.status).toBe(201)
    const {token} = await acquired.json() as {token: string}

    const busy = await call('tab-b', 'POST', '/heavy-leases', {kind: 'videoImages'})
    expect(busy.status).toBe(409)
    expect(await busy.json()).toMatchObject({code: 'heavy_task_busy', blockedBy: 'mediaAdding'})

    expect(await (await call('tab-b', 'GET', '/')).json()).toMatchObject({heavy: ['mediaAdding']})
    expect(await (await call('tab-a', 'GET', '/')).json()).toMatchObject({heavy: []})

    expect((await call('tab-a', 'POST', `/heavy-leases/${token}/renew`)).status).toBe(204)
    expect((await call('tab-b', 'POST', `/heavy-leases/${token}/renew`)).status).toBe(404)

    expect((await call('tab-b', 'DELETE', `/heavy-leases/${token}`)).status).toBe(204)
    expect((await call('tab-b', 'POST', '/heavy-leases', {kind: 'videoImages'})).status).toBe(409)
    await call('tab-a', 'DELETE', `/heavy-leases/${token}`)
    expect((await call('tab-b', 'POST', '/heavy-leases', {kind: 'videoImages'})).status).toBe(201)
  })

  it('rejects unknown kinds', async () => {
    const call = await start()
    expect((await call('tab-a', 'POST', '/heavy-leases', {kind: 'constructor'})).status).toBe(400)
  })
})
