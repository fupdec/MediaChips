import {describe, expect, it} from 'vitest'
import express, {type Request} from 'express'
import type {AddressInfo} from 'node:net'
import {completeOAuth, oauthLaunchMode, oauthResultPage, parseOAuthReturnUrl, registerOAuthHandler, sendOAuthResult} from './oauthFlow'

const request = (remoteAddress: string, forwarded?: string) =>
  ({socket: {remoteAddress}, headers: forwarded ? {'x-forwarded-for': forwarded} : {}}) as unknown as Request
const STATE = 'a'.repeat(64)
const LOOPBACK = 'http://127.0.0.1:12321/api/drive/oauth/callback'

describe('oauthLaunchMode', () => {
  it('returns directly to a loopback callback only for a browser on the API machine', () => {
    expect(oauthLaunchMode(request('127.0.0.1'), LOOPBACK)).toBe('callback')
    expect(oauthLaunchMode(request('::ffff:127.0.0.1'), LOOPBACK)).toBe('callback')
    expect(oauthLaunchMode(request('::1'), LOOPBACK)).toBe('callback')
    expect(oauthLaunchMode(request('192.168.1.20'), LOOPBACK)).toBe('paste')
    expect(oauthLaunchMode(request('172.17.0.1'), LOOPBACK)).toBe('paste')
    expect(oauthLaunchMode(request('127.0.0.1', '192.168.1.20'), LOOPBACK)).toBe('paste')
  })
  it('always uses public callbacks directly', () => {
    expect(oauthLaunchMode(request('192.168.1.20'), 'https://media.example.com/api/drive/oauth/callback')).toBe('callback')
  })
})

describe('parseOAuthReturnUrl', () => {
  it('reads state, code and error from the pasted address', () => {
    expect(parseOAuthReturnUrl(`${LOOPBACK}?state=${STATE}&code=abc`)).toEqual({state: STATE, code: 'abc', error: undefined})
    expect(parseOAuthReturnUrl(`  ${LOOPBACK}?state=${STATE}&error=access_denied `)).toMatchObject({error: 'access_denied'})
  })
  it('rejects anything without a valid state', () => {
    for (const value of ['', 'not a url', `${LOOPBACK}?code=abc`, `${LOOPBACK}?state=short&code=abc`, 42]) expect(parseOAuthReturnUrl(value)).toBeNull()
  })
})

describe('completeOAuth', () => {
  it('dispatches by state to the provider that started sign-in', async () => {
    const calls: string[] = []
    const dispose = registerOAuthHandler({owns: state => state === STATE, async complete(state, code) { calls.push(`${state}:${code}`); return {ok: true} }})
    try {
      expect(await completeOAuth(STATE, 'code', undefined)).toEqual({ok: true})
      expect(await completeOAuth('b'.repeat(64), 'code', undefined)).toMatchObject({ok: false, code: 'expired'})
      expect(calls).toEqual([`${STATE}:code`])
    } finally { dispose() }
  })
  it('escapes messages in the result page', () => {
    expect(oauthResultPage({ok: false, code: 'x', message: '<script>'})).toContain('&lt;script&gt;')
  })
  it('keeps the sign-in window attached to the app so it can be closed', async () => {
    const app = express()
    app.use((_req, res, next) => { res.setHeader('Cross-Origin-Opener-Policy', 'same-origin-allow-popups'); next() })
    app.get('/ok', (_req, res) => sendOAuthResult(res, {ok: true}))
    app.get('/failed', (_req, res) => sendOAuthResult(res, {ok: false, code: 'expired', message: 'Expired'}))
    const server = app.listen(0, '127.0.0.1')
    await new Promise(resolve => server.once('listening', resolve))
    try {
      const base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
      const ok = await fetch(`${base}/ok`)
      expect(ok.status).toBe(200)
      expect(ok.headers.get('cross-origin-opener-policy')).toBe('unsafe-none')
      const failed = await fetch(`${base}/failed`)
      expect(failed.status).toBe(400)
      expect(failed.headers.get('cross-origin-opener-policy')).toBe('unsafe-none')
    } finally { await new Promise(resolve => server.close(resolve)) }
  })
})
