/** @vitest-environment node */
import express from 'express'
import type {AddressInfo} from 'node:net'
import type {Server} from 'node:http'
import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import type {ApiDb} from '../types/db'
import {png} from '../db/testUtils/comicFixtures'
import {ComicError} from '../services/comicPages'
import type {ComicService} from '../services/comics'
import {createMediaComicController} from './MediaComic.controller'

const page = vi.fn()
let server: Server
let base: string

beforeEach(async () => {
  const controller = createMediaComicController({} as ApiDb, {page} as unknown as ComicService)
  const app = express()
  app.get('/:id/pages/:index', controller.page)
  await new Promise<void>((resolve) => { server = app.listen(0, '127.0.0.1', () => resolve()) })
  base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
})
afterEach(() => { page.mockReset(); server.close() })

it('sends a page that can neither run scripts nor be taken for another type', async () => {
  const data = png(255, 0, 0)
  page.mockResolvedValue({data, mime: 'image/png'})
  const response = await fetch(`${base}/1/pages/2`)
  expect(page).toHaveBeenCalledWith(expect.anything(), 1, 2)
  expect(response.headers.get('content-type')).toBe('image/png')
  expect(response.headers.get('x-content-type-options')).toBe('nosniff')
  expect(response.headers.get('content-security-policy')).toContain('sandbox')
  expect(Buffer.from(await response.arrayBuffer())).toEqual(data)
})

it('shrinks a page for the thumbnail strip, but sends an undecodable one as it is', async () => {
  const {default: sharp} = await import('sharp')
  page.mockResolvedValueOnce({data: await sharp(png(1, 2, 3)).resize(800, 1200).png().toBuffer(), mime: 'image/png'})
  const small = await fetch(`${base}/1/pages/0?maxEdge=200`)
  expect(small.headers.get('content-type')).toBe('image/jpeg')
  expect(await sharp(Buffer.from(await small.arrayBuffer())).metadata()).toMatchObject({height: 200})

  page.mockResolvedValueOnce({data: Buffer.from('broken'), mime: 'image/png'})
  expect(await (await fetch(`${base}/1/pages/0?maxEdge=200`)).text()).toBe('broken')
})

it('reports a reason the reader can explain and hides file paths', async () => {
  page.mockRejectedValueOnce(new ComicError('comic_encrypted', 'x'))
  const encrypted = await fetch(`${base}/1/pages/0`)
  expect([encrypted.status, await encrypted.json()]).toEqual([422, {message: 'x', code: 'comic_encrypted'}])

  page.mockRejectedValueOnce(Object.assign(new Error("EACCES: open '/home/me/a.cbz'"), {syscall: 'open'}))
  const unreadable = await fetch(`${base}/1/pages/0`)
  expect(unreadable.status).toBe(404)
  expect(await unreadable.text()).not.toContain('/home/me')
  expect((await fetch(`${base}/1/pages/-1`)).status).toBe(400)
})
