import {afterEach, describe, expect, it, vi} from 'vitest'
import {subscribeShowInLibraryRelay} from '@/composable/useShowInLibrary'

describe('subscribeShowInLibraryRelay', () => {
  afterEach(() => {
    delete window.electronAPI
  })

  it('passes valid requests on and drops malformed ones', () => {
    let deliver!: (data: unknown) => void
    window.electronAPI = {
      on: (_channel: string, callback: (data: unknown) => void) => {
        deliver = callback
        return () => {}
      },
    } as never
    const onRequest = vi.fn()
    subscribeShowInLibraryRelay(onRequest)

    deliver(null)
    deliver({id: 'x'})
    deliver({id: 0})
    expect(onRequest).not.toHaveBeenCalled()

    deliver({id: 7, mediaTypeId: 2})
    expect(onRequest).toHaveBeenCalledWith({id: 7, mediaTypeId: 2})
  })
})
