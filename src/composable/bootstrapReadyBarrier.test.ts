import {describe, expect, it, vi} from 'vitest'
import {runBootstrapContentReady} from './bootstrapReadyBarrier'

describe('runBootstrapContentReady', () => {
  it('marks content ready after catalogs without waiting for plugins or machine id', async () => {
    const order: string[] = []
    let finishPlugins!: () => void
    let finishMachineId!: () => void

    const plugins = new Promise<void>((resolve) => {
      finishPlugins = resolve
    })
    const machineId = new Promise<void>((resolve) => {
      finishMachineId = resolve
    })

    const ready = runBootstrapContentReady({
      loadCatalogs: async () => {
        order.push('catalogs')
      },
      onContentReady: async () => {
        order.push('ready')
      },
      bootstrapPlugins: async () => {
        order.push('plugins-start')
        await plugins
        order.push('plugins-end')
      },
      ensureMachineId: async () => {
        order.push('machine-start')
        await machineId
        order.push('machine-end')
      },
    })

    await vi.waitFor(() => {
      expect(order).toEqual(['plugins-start', 'machine-start', 'catalogs', 'ready'])
    })

    const background = await ready
    expect(order).toContain('ready')
    expect(order).not.toContain('plugins-end')
    expect(order).not.toContain('machine-end')

    finishPlugins()
    finishMachineId()
    await Promise.all([background.plugins, background.machineId])
    expect(order).toEqual([
      'plugins-start',
      'machine-start',
      'catalogs',
      'ready',
      'plugins-end',
      'machine-end',
    ])
  })

  it('still reaches content ready when background work fails', async () => {
    const order: string[] = []
    await runBootstrapContentReady({
      loadCatalogs: async () => {
        order.push('catalogs')
      },
      onContentReady: () => {
        order.push('ready')
      },
      bootstrapPlugins: async () => {
        throw new Error('plugin boom')
      },
      ensureMachineId: async () => {
        throw new Error('machine boom')
      },
    })
    expect(order).toEqual(['catalogs', 'ready'])
  })
})
