import {afterEach, expect, it, vi} from 'vitest'
import {contentHeaderCover} from '@/composable/contentHeader'
import {scrollMainToSelector} from './mainScroll'

afterEach(() => {
  document.body.innerHTML = ''
  contentHeaderCover.value = 0
})

function setup(top: number) {
  document.body.innerHTML = '<div class="main-scroll"><div id="panel"></div></div>'
  const scroller = document.querySelector<HTMLElement>('.main-scroll')!
  const panel = document.querySelector<HTMLElement>('#panel')!
  Object.defineProperty(scroller, 'clientHeight', {value: 800})
  scroller.scrollTop = 1000
  scroller.getBoundingClientRect = () => ({top: 0}) as DOMRect
  panel.getBoundingClientRect = () => ({top}) as DOMRect
  const scrollTo = vi.fn()
  scroller.scrollTo = scrollTo as unknown as typeof scroller.scrollTo
  contentHeaderCover.value = 48
  scrollMainToSelector('#panel')
  return scrollTo
}

it('scrolls an element to just below the floating header', () => {
  expect(setup(-500)).toHaveBeenCalledWith({top: 1000 - 500 - 48 - 8, behavior: 'smooth'})
})

it('leaves the page alone when the element is already in view under the header', () => {
  expect(setup(56)).not.toHaveBeenCalled()
})
