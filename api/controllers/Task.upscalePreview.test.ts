// @vitest-environment node
import {createServer, type Server} from 'http'
import type {AddressInfo} from 'net'
import express, {type RequestHandler} from 'express'
import {afterEach, beforeEach, expect, it, vi} from 'vitest'

const {upscalePreviewFrame} = vi.hoisted(() => ({upscalePreviewFrame: vi.fn()}))
vi.mock('../services/videoUpscaleService', async (original) => ({...await original<object>(), upscalePreviewFrame}))
vi.mock('../db/repositories/media', () => ({
  createMediaRepository: () => ({findById: () => ({id: 1, path: '/v/a.mp4', mediaTypeId: 1})}),
}))
vi.mock('../db/repositories/mediaTypes', () => ({createMediaTypesRepository: () => ({findById: () => ({type: 'video'})})}))
vi.mock('../utils/mediaType', async (original) => ({...await original<object>(), isVideoMediaType: () => true}))
import createTaskController from './Task.controller'

let server: Server, url: string
beforeEach(async () => {
  upscalePreviewFrame.mockReset()
  const controller = createTaskController({drizzle: {}, sqlite: {}, path: '/tmp/db'} as never)
  const app = express()
  app.use(express.json())
  app.post('/frame', controller.upscalePreviewFrame as unknown as RequestHandler)
  server = createServer(app)
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
  url = `http://127.0.0.1:${(server.address() as AddressInfo).port}/frame`
})
afterEach(() => new Promise<void>((resolve) => { server.closeAllConnections(); server.close(() => resolve()) }))

const send = (signal?: AbortSignal) => fetch(url, {
  method: 'POST',
  signal,
  headers: {'Content-Type': 'application/json'},
  body: JSON.stringify({item: {id: 1, path: '/v/a.mp4'}, options: {mode: 'fast', scale: 2}}),
})

it('does not take the end of the request body for a client that left', async () => {
  upscalePreviewFrame.mockImplementation(async (_db, _item, _options, signal: AbortSignal) => {
    await new Promise((resolve) => setTimeout(resolve, 50))
    return {aborted: signal.aborted}
  })
  const response = await send()
  expect(response.status).toBe(200)
  expect(JSON.stringify(await response.json())).toContain('"aborted":false')
})

it('stops the frame when the client leaves', async () => {
  let frameSignal: AbortSignal | undefined
  upscalePreviewFrame.mockImplementation((_db, _item, _options, signal: AbortSignal) => {
    frameSignal = signal
    return new Promise((_resolve, reject) => signal.addEventListener('abort', () => reject(new Error('cancelled'))))
  })
  const client = new AbortController()
  const request = send(client.signal).catch(() => undefined)
  await vi.waitFor(() => expect(frameSignal).toBeDefined())
  expect(frameSignal!.aborted).toBe(false)
  client.abort()
  await request
  await vi.waitFor(() => expect(frameSignal!.aborted).toBe(true))
})
