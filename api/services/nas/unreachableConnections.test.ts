import {describe, expect, it} from 'vitest'
import {NasError} from './errors'
import {createUnreachableConnections} from './unreachableConnections'

const offline = () => Object.assign(new Error('getaddrinfo ENOTFOUND nas.example'), {code: 'ENOTFOUND'})

function setup() {
  const clock = {t: 1_000}
  const memo = createUnreachableConnections({ttlMs: 30_000, threshold: 2, now: () => clock.t})
  return {clock, memo}
}

describe('createUnreachableConnections', () => {
  it('still tries again after one network failure, so a brief blip is retried', () => {
    const {memo} = setup()
    memo.noteFailure('nas-1', 'fp', offline())
    expect(() => memo.assertReachable('nas-1', 'fp')).not.toThrow()
  })

  it('fails at once with a network error after repeated failures, until the window ends', () => {
    const {clock, memo} = setup()
    memo.noteFailure('nas-1', 'fp', offline())
    memo.noteFailure('nas-1', 'fp', offline())
    let thrown: unknown
    try { memo.assertReachable('nas-1', 'fp') } catch (err) { thrown = err }
    expect(thrown).toBeInstanceOf(NasError)
    expect((thrown as NasError).code).toBe('network_error')
    expect(() => memo.assertReachable('nas-2', 'fp')).not.toThrow()

    clock.t += 30_000
    expect(() => memo.assertReachable('nas-1', 'fp')).not.toThrow()
    // The next real attempt fails again: the connection is skipped for another window.
    memo.noteFailure('nas-1', 'fp', offline())
    expect(() => memo.assertReachable('nas-1', 'fp')).toThrow()
  })

  it('forgets the failures after a successful connect or a settings change', () => {
    const {memo} = setup()
    memo.noteFailure('nas-1', 'fp', offline())
    memo.noteFailure('nas-1', 'fp', offline())
    expect(() => memo.assertReachable('nas-1', 'new-settings')).not.toThrow()
    expect(() => memo.assertReachable('nas-1', 'fp')).not.toThrow()

    memo.noteFailure('nas-1', 'fp', offline())
    memo.noteFailure('nas-1', 'fp', offline())
    memo.noteSuccess('nas-1')
    expect(() => memo.assertReachable('nas-1', 'fp')).not.toThrow()
  })

  it('ignores cancellations and errors that are not about reaching the server', () => {
    const {memo} = setup()
    const controller = new AbortController()
    controller.abort()
    memo.noteFailure('nas-1', 'fp', offline(), controller.signal)
    memo.noteFailure('nas-1', 'fp', offline(), controller.signal)
    memo.noteFailure('nas-1', 'fp', new NasError('auth_required', 'Sign in.', 409))
    memo.noteFailure('nas-1', 'fp', new NasError('not_found', 'Missing.', 404))
    expect(() => memo.assertReachable('nas-1', 'fp')).not.toThrow()
  })
})
