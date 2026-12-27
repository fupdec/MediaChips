// @vitest-environment node
import {describe, expect, it} from 'vitest'
import {isLocalSetupRequest, isLoopbackAddress, isLoopbackHost} from './requestTrust'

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
      hostname: 'media.example.com',
    } as never)).toBe(false)
    expect(isLocalSetupRequest({
      socket: {remoteAddress: '127.0.0.1'},
      hostname: 'localhost',
    } as never)).toBe(true)
  })
})
