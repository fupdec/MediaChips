import {describe, expect, it} from 'vitest'
import {shouldKeepMediaAddingHost} from './mediaAddingHost'

describe('shouldKeepMediaAddingHost', () => {
  it('stays down without a remote import', () => {
    expect(shouldKeepMediaAddingHost({
      active: false, dialogProcess: false, remoteImport: null,
    })).toBe(false)
  })

  it('stays up while the remote run is active', () => {
    expect(shouldKeepMediaAddingHost({
      active: true, dialogProcess: false, remoteImport: {retry: null},
    })).toBe(true)
  })

  it('stays up after stop so Retry can call back into the source', () => {
    expect(shouldKeepMediaAddingHost({
      active: false, dialogProcess: true, remoteImport: {retry: async () => undefined},
    })).toBe(true)
    expect(shouldKeepMediaAddingHost({
      active: false, dialogProcess: false, remoteImport: {retry: async () => undefined},
    })).toBe(true)
  })

  it('drops the host after a finished run with nothing left to retry', () => {
    expect(shouldKeepMediaAddingHost({
      active: false, dialogProcess: false, remoteImport: {retry: null},
    })).toBe(false)
  })
})
