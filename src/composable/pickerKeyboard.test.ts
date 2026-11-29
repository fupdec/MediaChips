import {describe, expect, it, vi} from 'vitest'
import {usePickerKeyboard} from './pickerKeyboard'

function setup(count = 3) {
  const root = document.createElement('div')
  const clicks: number[] = []
  for (let i = 0; i < count; i++) {
    const button = document.createElement('button')
    button.className = 'filters-picker__item' + (i === 1 ? ' filters-picker__item--active' : '')
    button.scrollIntoView = vi.fn()
    button.addEventListener('click', () => clicks.push(i))
    root.appendChild(button)
  }
  const kbd = usePickerKeyboard(() => root)
  const marked = () => Array.from(root.children).findIndex((el) => el.hasAttribute('data-kbd'))
  const key = (name: string) => new KeyboardEvent('keydown', {key: name})
  return {kbd, marked, clicks, key}
}

describe('usePickerKeyboard', () => {
  it('starts on the first, the selected or no option', () => {
    const {kbd, marked} = setup()
    kbd.reset('first')
    expect(marked()).toBe(0)
    kbd.reset('selected')
    expect(marked()).toBe(1)
    kbd.reset('none')
    expect(marked()).toBe(-1)
  })

  it('moves horizontally with wrap-around only when allowed', () => {
    const {kbd, marked, key} = setup()
    kbd.reset('first')
    expect(kbd.handle(key('ArrowRight'))).toBe(false)
    expect(kbd.handle(key('ArrowRight'), {horizontal: true})).toBe(true)
    expect(marked()).toBe(1)
    kbd.handle(key('ArrowLeft'), {horizontal: true})
    kbd.handle(key('ArrowLeft'), {horizontal: true})
    expect(marked()).toBe(2)
  })

  it('activates the marked option with Enter and ignores Enter without one', () => {
    const {kbd, clicks, key} = setup()
    kbd.reset('none')
    expect(kbd.handle(key('Enter'))).toBe(false)
    kbd.reset('selected')
    expect(kbd.handle(key('Enter'))).toBe(true)
    expect(clicks).toEqual([1])
  })

  it('ignores unrelated keys and empty lists', () => {
    const {kbd, key} = setup(0)
    expect(kbd.handle(key('ArrowDown'))).toBe(false)
    const filled = setup()
    expect(filled.kbd.handle(filled.key('a'))).toBe(false)
  })
})
