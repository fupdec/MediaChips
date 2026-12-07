import {beforeEach, describe, expect, it, vi} from 'vitest'

const {checkFileExistsElectron, queueFileExistenceCheck} = vi.hoisted(() => ({
  checkFileExistsElectron: vi.fn(),
  queueFileExistenceCheck: vi.fn(),
}))

vi.mock('@/services/electronBridge', () => ({
  checkFileExistsElectron,
  isElectron: () => true,
}))
vi.mock('@/utils/fileExistenceBatcher', () => ({queueFileExistenceCheck}))
vi.mock('@/utils/apiBaseUrl', () => ({isViteDevProxyMode: () => true}))
vi.mock('@/services/apiClient', () => ({buildApiUrl: (p: string) => p, getApiBaseUrl: () => ''}))
vi.mock('@/services/typedApi', () => ({typedApi: {}}))

import {checkFileExists, invalidateFileExistsCache} from './fileService'

describe('checkFileExists drive root probe', () => {
  beforeEach(() => {
    invalidateFileExistsCache()
    checkFileExistsElectron.mockReset()
    queueFileExistenceCheck.mockReset()
  })

  it('probes an unplugged drive once for all of its cards', async () => {
    checkFileExistsElectron.mockResolvedValue(false)

    const results = await Promise.all([
      checkFileExists('/Volumes/Gone/a.jpg'),
      checkFileExists('/Volumes/Gone/b.jpg'),
      checkFileExists('/Volumes/Gone/c.jpg'),
    ])

    expect(results).toEqual([false, false, false])
    expect(checkFileExistsElectron).toHaveBeenCalledTimes(1)
    expect(queueFileExistenceCheck).not.toHaveBeenCalled()
  })

  it('remembers an available drive and still checks each file', async () => {
    checkFileExistsElectron.mockResolvedValue(true)
    queueFileExistenceCheck.mockResolvedValue(true)

    await checkFileExists('/Volumes/Here/a.jpg')
    await checkFileExists('/Volumes/Here/b.jpg')

    expect(checkFileExistsElectron).toHaveBeenCalledTimes(1)
    expect(queueFileExistenceCheck).toHaveBeenCalledTimes(2)
  })

  it('skips the probe for files on the system disk', async () => {
    queueFileExistenceCheck.mockResolvedValue(true)

    expect(await checkFileExists('/Users/anna/a.jpg')).toBe(true)
    expect(checkFileExistsElectron).not.toHaveBeenCalled()
  })
})
