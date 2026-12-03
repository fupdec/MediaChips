import {describe, expect, it} from 'vitest'
import {createContextMenuActivationGuard} from './contextMenuActivation'

const itemA = {} as EventTarget
const itemB = {} as EventTarget
const ev = (button: number, currentTarget: EventTarget) => ({button, currentTarget})

describe('createContextMenuActivationGuard', () => {
  const setup = () => {
    let t = 1000
    const guard = createContextMenuActivationGuard(() => t, 300)
    guard.opened()
    return {guard, advance: (ms: number) => { t += ms }}
  }

  it('activates a normal left click on the same item after the delay', () => {
    const {guard, advance} = setup()
    advance(400)
    guard.press(ev(0, itemA))
    expect(guard.release(ev(0, itemA))).toBe(true)
  })

  it('ignores a release without a press inside the menu (right-click that opened it)', () => {
    const {guard, advance} = setup()
    advance(50)
    expect(guard.release(ev(2, itemA))).toBe(false)
    expect(guard.release(ev(0, itemA))).toBe(false)
  })

  it('ignores a press that comes right after opening (double click)', () => {
    const {guard, advance} = setup()
    advance(100)
    guard.press(ev(0, itemA))
    expect(guard.release(ev(0, itemA))).toBe(false)
  })

  it('ignores non-primary buttons and releases on another item', () => {
    const {guard, advance} = setup()
    advance(400)
    guard.press(ev(2, itemA))
    expect(guard.release(ev(2, itemA))).toBe(false)
    guard.press(ev(0, itemA))
    expect(guard.release(ev(0, itemB))).toBe(false)
  })

  it('consumes the press so one press activates once', () => {
    const {guard, advance} = setup()
    advance(400)
    guard.press(ev(0, itemA))
    expect(guard.release(ev(0, itemA))).toBe(true)
    expect(guard.release(ev(0, itemA))).toBe(false)
  })

  it('reopening resets the delay', () => {
    const {guard, advance} = setup()
    advance(400)
    guard.opened()
    guard.press(ev(0, itemA))
    expect(guard.release(ev(0, itemA))).toBe(false)
  })
})
