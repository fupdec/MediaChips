import {getMainScrollEl} from '@/utils/mainScroll'

/** Everything below the line counts as inside, however far down the page starts the element. */
const BELOW = '100000px'

/** The element left through the line (it is above it, not just hidden). */
export function isAboveEdge(
  entry: Pick<IntersectionObserverEntry, 'isIntersecting' | 'boundingClientRect'>,
): boolean {
  return !entry.isIntersecting && entry.boundingClientRect.height > 0
}

/**
 * Reports whether `el` is above a horizontal line `offset` px below the top of the page scroller
 * (a negative offset puts the line above the visible area). Returns the stop function.
 */
export function observeScrollEdge(
  el: HTMLElement,
  offset: number,
  onChange: (above: boolean) => void,
): () => void {
  if (typeof IntersectionObserver === 'undefined') return () => {}
  const observer = new IntersectionObserver((entries) => {
    const entry = entries.at(-1)
    if (entry) onChange(isAboveEdge(entry))
  }, {
    root: getMainScrollEl(),
    rootMargin: `${-Math.round(offset)}px 0px ${BELOW} 0px`,
  })
  observer.observe(el)
  return () => observer.disconnect()
}
