import { describe, expect, it, beforeEach, afterEach } from 'vitest'
import express from 'express'
import { createServer, get } from 'node:http'
import type { AddressInfo } from 'node:net'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { createExpressApp, setupStaticApp } from './createApp'

async function fetchText(url: string) {
  const response = await fetch(url, {
    headers: {Accept: 'text/html,application/xhtml+xml'},
  })

  return {
    status: response.status,
    text: await response.text(),
  }
}

let staticDir = ''

beforeEach(() => {
  staticDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mediachips-static-'))
  fs.mkdirSync(path.join(staticDir, 'assets'), {recursive: true})
  fs.writeFileSync(
    path.join(staticDir, 'index.html'),
    '<!DOCTYPE html><html><body><div id="app">MediaChips</div><script src="./assets/app.js"></script></body></html>',
  )
  fs.writeFileSync(path.join(staticDir, 'assets', 'app.js'), 'console.log("app")')
})

afterEach(() => {
  fs.rmSync(staticDir, {recursive: true, force: true})
})

describe('setupStaticApp', () => {
  it('serves index.html for client-side routes', async () => {
    const app = express()
    setupStaticApp(app, staticDir)

    const server = createServer(app)
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
    const address = server.address()
    if (!address || typeof address === 'string') {
      throw new Error('Failed to resolve test server port')
    }

    try {
      const baseUrl = `http://127.0.0.1:${address.port}`
      const home = await fetchText(`${baseUrl}/`)
      const settings = await fetchText(`${baseUrl}/settings`)

      expect(home.status).toBe(200)
      expect(home.text).toMatch(/MediaChips|id="app"/)
      expect(settings.status).toBe(200)
      expect(settings.text).toMatch(/MediaChips|id="app"/)
    } finally {
      await new Promise<void>((resolve, reject) => {
        server.close((error) => (error ? reject(error) : resolve()))
      })
    }
  })

  it('does not strip query strings from /api/get-file when static is mounted', async () => {
    const app = express()
    app.get('/api/get-file', (req, res) => {
      res.json({url: req.query.url ?? null})
    })
    setupStaticApp(app, staticDir)

    const server = createServer(app)
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
    const address = server.address()
    if (!address || typeof address === 'string') {
      throw new Error('Failed to resolve test server port')
    }

    try {
      const response = await fetch(
        `http://127.0.0.1:${address.port}/api/get-file?url=${encodeURIComponent('meta/1_main.jpg')}`,
      )
      expect(response.status).toBe(200)
      await expect(response.json()).resolves.toEqual({url: 'meta/1_main.jpg'})
    } finally {
      await new Promise<void>((resolve, reject) => {
        server.close((error) => (error ? reject(error) : resolve()))
      })
    }
  })

  it('does not rewrite mixed-case API paths through the SPA fallback', async () => {
    const app = express()
    setupStaticApp(app, staticDir)
    app.get('/api/get-file', (req, res) => {
      res.json({url: req.query.url ?? null})
    })

    const server = createServer(app)
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
    const address = server.address()
    if (!address || typeof address === 'string') {
      throw new Error('Failed to resolve test server port')
    }

    try {
      const response = await fetch(
        `http://127.0.0.1:${address.port}/API/get-file?url=${encodeURIComponent('meta/1_main.jpg')}`,
        {headers: {Accept: 'text/html,application/xhtml+xml'}},
      )
      expect(response.status).toBe(200)
      await expect(response.json()).resolves.toEqual({url: 'meta/1_main.jpg'})
    } finally {
      await new Promise<void>((resolve, reject) => {
        server.close((error) => (error ? reject(error) : resolve()))
      })
    }
  })

  it('serves built assets without SPA fallback', async () => {
    const app = express()
    setupStaticApp(app, staticDir)

    const server = createServer(app)
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
    const address = server.address()
    if (!address || typeof address === 'string') {
      throw new Error('Failed to resolve test server port')
    }

    try {
      const indexHtml = await fetch(`http://127.0.0.1:${address.port}/`)
      const policy = indexHtml.headers.get('content-security-policy')?.split('; ')
      expect(policy).toContain("default-src 'self'")
      expect(policy).toContain("script-src 'self' 'wasm-unsafe-eval'")
      const loopback = `http://127.0.0.1:${address.port}`
      expect(policy).toContain(`img-src 'self' ${loopback} https: data: blob:`)
      expect(policy).toContain(`media-src 'self' ${loopback} blob: data:`)
      expect(policy).toContain(`connect-src 'self' ${loopback} ws://127.0.0.1:${address.port} https://mediachips.app blob: data:`)
      const html = await indexHtml.text()
      const scriptMatch = html.match(/src="(\.\/)?(assets\/[^"]+\.js)"/)
      expect(scriptMatch?.[2] ?? scriptMatch?.[1]).toBeTruthy()

      const assetPath = (scriptMatch?.[2] ?? scriptMatch?.[1] ?? '').replace(/^\.\//, '')
      const assetResponse = await fetch(`http://127.0.0.1:${address.port}/${assetPath}`, {
        headers: {Accept: '*/*'},
      })

      expect(assetResponse.status).toBe(200)
      expect(assetResponse.headers.get('content-type')).toMatch(/javascript|ecmascript|text\/javascript/)
      expect(await assetResponse.text()).not.toMatch(/^<!DOCTYPE html>/)
    } finally {
      await new Promise<void>((resolve, reject) => {
        server.close((error) => (error ? reject(error) : resolve()))
      })
    }
  })
})

describe('static app CSP by Host', () => {
  async function policyFor(host: string): Promise<string[]> {
    const app = express()
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mediachips-csp-'))
    fs.writeFileSync(path.join(dir, 'index.html'), '<!DOCTYPE html>')
    setupStaticApp(app, dir)
    const server = createServer(app)
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
    const {port} = server.address() as AddressInfo
    try {
      // fetch() does not allow overriding Host.
      return await new Promise((resolve, reject) => {
        get({host: '127.0.0.1', port, path: '/', headers: {host}}, (res) => {
          res.resume()
          resolve(String(res.headers['content-security-policy']).split('; '))
        }).on('error', reject)
      })
    } finally {
      await new Promise<void>((resolve) => server.close(() => resolve()))
      fs.rmSync(dir, {recursive: true, force: true})
    }
  }

  it('lets the Electron page on localhost reach the API on 127.0.0.1', async () => {
    const policy = await policyFor('localhost:12400')
    expect(policy).toContain("connect-src 'self' http://127.0.0.1:12400 ws://127.0.0.1:12400 https://mediachips.app blob: data:")
    expect(policy).toContain("img-src 'self' http://127.0.0.1:12400 https: data: blob:")
    expect(policy).toContain("media-src 'self' http://127.0.0.1:12400 blob: data:")
  })

  it('adds no loopback sources for network clients', async () => {
    const policy = await policyFor('192.168.1.20:12321')
    expect(policy).toContain("connect-src 'self' https://mediachips.app blob: data:")
    expect(policy).toContain("img-src 'self' https: data: blob:")
    expect(policy).toContain("media-src 'self' blob: data:")
  })
})

describe('createExpressApp security headers', () => {
  it('sets referrer, framing and permission headers on API responses', async () => {
    const {app} = createExpressApp()
    app.get('/api/health', (_req, res) => res.json({ok: true}))

    const server = createServer(app)
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
    const address = server.address()
    if (!address || typeof address === 'string') {
      throw new Error('Failed to resolve test server port')
    }

    try {
      const response = await fetch(`http://127.0.0.1:${address.port}/api/health`)
      expect(response.status).toBe(200)
      expect(response.headers.get('referrer-policy')).toBe('no-referrer')
      expect(response.headers.get('x-content-type-options')).toBe('nosniff')
      expect(response.headers.get('x-frame-options')).toBe('SAMEORIGIN')
      expect(response.headers.get('cross-origin-opener-policy')).toBe('same-origin-allow-popups')
      expect(response.headers.get('permissions-policy')).toContain('camera=()')
    } finally {
      await new Promise<void>((resolve, reject) => {
        server.close((error) => (error ? reject(error) : resolve()))
      })
    }
  })
})
