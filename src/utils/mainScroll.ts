import {contentHeaderCover} from '@/composable/contentHeader'

export const MAIN_SCROLL_SELECTOR = '.main-scroll'

export function getMainScrollEl(): Element | null {
  return document.querySelector(MAIN_SCROLL_SELECTOR)
}

/** True when element content exceeds one viewport (vertical scroll is possible). */
export function isElementVerticallyScrollable(
  el: Element | null,
  threshold = 1,
): boolean {
  if (!(el instanceof HTMLElement)) return false
  return el.scrollHeight > el.clientHeight + threshold
}

export function isMainScrollOverflowing(threshold = 1): boolean {
  return isElementVerticallyScrollable(getMainScrollEl(), threshold)
}

interface ScrollMainToOptions {
  top?: number
  behavior?: ScrollBehavior
}

export function scrollMainTo(options: number | ScrollMainToOptions = {}): void {
  const el = getMainScrollEl()
  const top = typeof options === 'number' ? options : options.top ?? 0
  const behavior = typeof options === 'number' ? 'smooth' : options.behavior ?? 'smooth'

  if (el) {
    el.scrollTo({ top, behavior })
    return
  }

  window.scrollTo({ top, behavior })
}

interface ScrollMainToSelectorOptions {
  offset?: number
  behavior?: ScrollBehavior
  attempts?: number
}

export function scrollMainToSelector(
  selector: string,
  options: ScrollMainToSelectorOptions = {},
): void {
  const {
    offset = 8,
    behavior = 'smooth',
    attempts = 24,
  } = options

  const scrollContainer = getMainScrollEl() as HTMLElement | null
  const element = document.querySelector(selector) as HTMLElement | null

  if (scrollContainer && element) {
    // The floating content header covers the top of the scroller.
    const visibleTop = element.getBoundingClientRect().top
      - scrollContainer.getBoundingClientRect().top
      - contentHeaderCover.value
    // Already in view near the top (e.g. inside the stuck deck): moving the page would only lose the place.
    if (visibleTop >= 0 && visibleTop < scrollContainer.clientHeight / 2) return
    const top = visibleTop + scrollContainer.scrollTop

    scrollContainer.scrollTo({
      top: Math.max(0, top - offset),
      behavior,
    })
    return
  }

  if (attempts <= 0) return

  requestAnimationFrame(() => {
    scrollMainToSelector(selector, {...options, attempts: attempts - 1})
  })
}
