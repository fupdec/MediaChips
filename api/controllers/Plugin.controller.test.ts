/** @vitest-environment node */
import {describe, expect, it, vi} from 'vitest'
import type {ApiRequest, ApiResponse} from '../types/http'

vi.mock('../services/pluginInstall', () => ({
  installPluginFromPath: vi.fn(async () => ({manifest: {id: 'demo'}})),
  listInstalledUserPlugins: vi.fn(() => []),
  uninstallPlugin: vi.fn(async () => undefined),
}))

vi.mock('../services/pluginMainRuntime', () => ({
  remountPluginMainsAfterInstall: vi.fn(),
}))

import createPluginController from './Plugin.controller'

function createResponse() {
  const res = {
    statusCode: 200,
    body: undefined as unknown,
    status(code: number) {
      this.statusCode = code
      return this
    },
    send(payload: unknown) {
      this.body = payload
      return this
    },
  }
  return res as typeof res & ApiResponse
}

describe('Plugin controller locality', () => {
  it('refuses install and uninstall from a remote host', async () => {
    const controller = createPluginController({} as never)
    const remote = {
      socket: {remoteAddress: '192.168.1.8'},
      headers: {host: 'media.example.com'},
      body: {path: '/tmp/plugin.zip', id: 'demo'},
    } as unknown as ApiRequest

    const installRes = createResponse()
    await controller.install(remote, installRes)
    expect(installRes.statusCode).toBe(403)

    const uninstallRes = createResponse()
    await controller.uninstall(remote, uninstallRes)
    expect(uninstallRes.statusCode).toBe(403)
  })

  it('allows install from this computer', async () => {
    const controller = createPluginController({} as never)
    const local = {
      socket: {remoteAddress: '127.0.0.1'},
      headers: {host: 'localhost'},
      body: {path: '/tmp/plugin.zip'},
    } as unknown as ApiRequest
    const res = createResponse()
    await controller.install(local, res)
    expect(res.statusCode).toBe(201)
  })
})
