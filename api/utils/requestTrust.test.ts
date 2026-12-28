// @vitest-environment node
import {afterEach, describe, expect, it} from 'vitest'
import {isLocalSetupRequest, isLoopbackAddress, isLoopbackHost} from './requestTrust'

const previousTrustProxy = process.env.MEDIA_CHIPS_TRUST_PROXY

afterEach(() => {
  if (previousTrustProxy === undefined) delete process.env.MEDIA_CHIPS_TRUST_PROXY
  else process.env.MEDIA_CHIPS_TRUST_PROXY = previousTrustProxy
})

describe('requestTrust', () => {
  it('recognises loopback sockets and hosts', () => {
    expect(isLoopbackAddress('127.0.0.1')).toBe(true)
    expect(isLoopbackAddress('::ffff:127.0.0.1')).toBe(true)
    expect(isLoopbackAddress('192.168.1.8')).toBe(false)
    expect(isLoopbackHost('localhost:12321')).toBe(true)
    expect(isLoopbackHost('media.example.com')).toBe(false)
  })

  it('treats a reverse-proxy Host as remote even when the socket is loopback', () => {
    expect(isLocalSetupRequest({
      socket: {remoteAddress: '127.0.0.1'},
      headers: {host: 'media.example.com'},
    } as never)).toBe(false)
    expect(isLocalSetupRequest({
      socket: {remoteAddress: '127.0.0.1'},
      headers: {host: 'localhost'},
    } as never)).toBe(true)
  })

  it('ignores a spoofed hostname and forwarded client headers', () => {
    expect(isLocalSetupRequest({
      socket: {remoteAddress: '127.0.0.1'},
      hostname: 'localhost',
      headers: {host: 'media.example.com'},
    } as never)).toBe(false)
    expect(isLocalSetupRequest({
      socket: {remoteAddress: '127.0.0.1'},
      headers: {host: 'localhost', 'x-forwarded-host': 'localhost'},
    } as never)).toBe(false)
    expect(isLocalSetupRequest({
      socket: {remoteAddress: '127.0.0.1'},
      headers: {host: '127.0.0.1', 'x-forwarded-for': '203.0.113.8'},
    } as never)).toBe(false)
  })

  it('never treats a trust-proxy deployment as local setup', () => {
    process.env.MEDIA_CHIPS_TRUST_PROXY = '1'
    expect(isLocalSetupRequest({
      socket: {remoteAddress: '127.0.0.1'},
      headers: {host: 'localhost'},
    } as never)).toBe(false)
  })
})
