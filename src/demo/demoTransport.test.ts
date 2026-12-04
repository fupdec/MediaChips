import axios, {AxiosError} from 'axios'
import {describe, expect, it, vi} from 'vitest'
import {createDemoFixtureIndex} from './demoFixtures'
import {
  DEMO_READ_ONLY_ERROR,
  DemoWebSocket,
  createDemoAxiosAdapter,
  createDemoFetch,
  isDemoServiceWorkerPath,
} from './demoTransport'

const index = createDemoFixtureIndex({
  version: 1,
  entries: [
    {method: 'GET', url: '/api/config', status: 200, data: {port: 12321}},
    {method: 'POST', url: '/api/media/items', body: '{"page":1}', status: 200, data: {results: [1]}},
  ],
})

function client(options = {}) {
  return axios.create({adapter: createDemoAxiosAdapter(Promise.resolve(index), options)})
}

describe('createDemoAxiosAdapter', () => {
  it('answers recorded requests on any backend origin', async () => {
    const {data, status} = await client().get('http://localhost:12321/api/config')
    expect(status).toBe(200)
    expect(data).toEqual({port: 12321})
    expect((await client().post('/api/media/items', {page: 1})).data).toEqual({results: [1]})
  })

  it('accepts ordinary writes', async () => {
    const {status, data} = await client().put('/api/Media/1', {favorite: 1})
    expect(status).toBe(200)
    expect(data).toEqual({id: 1, favorite: 1})
  })

  it('refuses writes that need a backend with a 403 and reports them', async () => {
    const onBlocked = vi.fn()
    const error = await client({onBlocked}).delete('/api/Plugin/1').catch((e: unknown) => e)
    expect(error).toBeInstanceOf(AxiosError)
    expect((error as AxiosError).response?.status).toBe(403)
    expect((error as AxiosError).response?.data).toMatchObject({error: DEMO_READ_ONLY_ERROR})
    expect(onBlocked).toHaveBeenCalledWith('DELETE', '/api/Plugin/1')
  })

  it('answers unrecorded reads with a 404 and reports them', async () => {
    const onMiss = vi.fn()
    const error = await client({onMiss}).get('/api/nothing').catch((e: unknown) => e)
    expect((error as AxiosError).response?.status).toBe(404)
    expect(onMiss).toHaveBeenCalledWith('GET', '/api/nothing')
  })

  it('never reaches hosts outside the API', async () => {
    const error = await client().get('https://example.com/latest.json').catch((e: unknown) => e)
    expect((error as AxiosError).code).toBe(AxiosError.ERR_NETWORK)
  })

  it('honours validateStatus', async () => {
    const response = await client().get('/api/nothing', {validateStatus: () => true})
    expect(response.status).toBe(404)
  })
})

describe('createDemoFetch', () => {
  it('answers API calls and leaves everything else, files included, to the network', async () => {
    const realFetch = vi.fn(async () => new Response('real'))
    const demoFetch = createDemoFetch(index, realFetch as unknown as typeof fetch)

    const api = await demoFetch('/api/media/items', {method: 'POST', body: '{"page":1}'})
    expect(await api.json()).toEqual({results: [1]})
    expect(realFetch).not.toHaveBeenCalled()

    await demoFetch('/demo/fixtures.json')
    await demoFetch('/api/get-file?url=%2Fa.jpg')
    await demoFetch('/api/video/12')
    expect(realFetch).toHaveBeenCalledTimes(3)
  })

  it('refuses writes that need a backend', async () => {
    const demoFetch = createDemoFetch(index, vi.fn() as unknown as typeof fetch)
    const response = await demoFetch(new Request('http://localhost/api/Task/scan', {method: 'POST', body: '{}'}))
    expect(response.status).toBe(403)
  })
})

describe('isDemoServiceWorkerPath', () => {
  it('matches the routes demo-sw.js serves', () => {
    expect(isDemoServiceWorkerPath('/api/get-file')).toBe(true)
    expect(isDemoServiceWorkerPath('/api/video/7')).toBe(true)
    expect(isDemoServiceWorkerPath('/api/video/7/playable')).toBe(false)
    expect(isDemoServiceWorkerPath('/api/config')).toBe(false)
  })
})

describe('DemoWebSocket', () => {
  it('opens on its own and closes cleanly', async () => {
    const socket = new DemoWebSocket('ws://localhost/watcher')
    const opened = new Promise((resolve) => {
      socket.onopen = resolve
    })
    expect(socket.readyState).toBe(DemoWebSocket.CONNECTING)
    await opened
    expect(socket.readyState).toBe(DemoWebSocket.OPEN)
    const onclose = vi.fn()
    socket.onclose = onclose
    socket.close()
    expect(socket.readyState).toBe(DemoWebSocket.CLOSED)
    expect(onclose).toHaveBeenCalledOnce()
  })
})
