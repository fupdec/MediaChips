import {onBeforeUnmount, watch, type Ref} from 'vue'
import {flowKeyframes, pairFlowItems, type FlowItem} from '@/utils/deckControlsFlow'

const RISE_MS = 420
const STAGGER_MS = 25
const FADE_MS = 200
/** Within the padding of the deck header: the deck card clips whatever leaves it. */
const DECK_RISE_PX = 8
const IN_PLACE: Keyframe = {opacity: 1, transform: 'translateY(0px)'}
const RISEN: Keyframe = {opacity: 0, transform: `translateY(${-DECK_RISE_PX}px)`}
const EASING = 'cubic-bezier(0.22, 1, 0.36, 1)'
/** While set, the app bar doesn't clip the rising buttons (control-deck.scss). */
const FLOWING_ATTRIBUTE = 'data-flowing'

function canAnimate(): boolean {
  return typeof Element.prototype.animate === 'function'
    && !window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
}

/** A lifeless copy of the deck's buttons at the same place in the deck header. */
function createGhost(source: HTMLElement): HTMLElement {
  const ghost = source.cloneNode(true) as HTMLElement
  // Typed-in values are not copied with the elements.
  const inputs = source.querySelectorAll('input')
  ghost.querySelectorAll('input').forEach((input, index) => { input.value = inputs[index].value })
  for (const el of ghost.querySelectorAll('[id]')) el.removeAttribute('id')
  ghost.removeAttribute(FLOWING_ATTRIBUTE)
  ghost.inert = true
  Object.assign(ghost.style, {
    position: 'absolute',
    left: `${source.offsetLeft}px`,
    top: `${source.offsetTop}px`,
    width: `${source.offsetWidth}px`,
    pointerEvents: 'none',
  })
  return ghost
}

/**
 * Animates the buttons changing hands between the control deck and the app bar. In the deck they
 * fade while moving a few pixels straight up (and back down when they return), so its card never
 * cuts them. In the app bar they rise from the height they had in the deck.
 */
export function useDeckControlsFlow(
  inAppBar: Readonly<Ref<boolean>>,
  controls: Ref<HTMLElement | null>,
  /** Empty block that stands in the deck for the buttons while they are in the app bar. */
  placeholder: Ref<HTMLElement | null>,
) {
  let before: FlowItem<Element>[] = []
  let ghost: HTMLElement | null = null
  let animations: Animation[] = []

  function measure(): FlowItem<Element>[] {
    return [...controls.value?.children ?? []]
      .map(el => ({el, rect: el.getBoundingClientRect()}))
      .filter(({rect}) => rect.width > 0 && rect.height > 0)
  }

  function stop() {
    for (const animation of animations) animation.cancel()
    animations = []
    ghost?.remove()
    ghost = null
    controls.value?.removeAttribute(FLOWING_ATTRIBUTE)
  }

  function fadeOutInDeck(): Animation[] {
    if (!ghost || !placeholder.value) return []
    placeholder.value.append(ghost)
    return [ghost.animate([IN_PLACE, RISEN], {duration: FADE_MS, easing: 'ease-out', fill: 'forwards'})]
  }

  function riseInAppBar(): Animation[] {
    const pairs = pairFlowItems(before, measure())
    before = []
    if (pairs.length === 0) return []
    controls.value?.setAttribute(FLOWING_ATTRIBUTE, '')
    return pairs.map(({item, from}, index) => item.el.animate(flowKeyframes(from, item.rect), {
      duration: RISE_MS,
      // The rightmost button leads.
      delay: (pairs.length - 1 - index) * STAGGER_MS,
      easing: EASING,
      fill: 'backwards',
    }))
  }

  function play(toAppBar: boolean) {
    if (!controls.value) return
    const started = toAppBar
      ? [...fadeOutInDeck(), ...riseInAppBar()]
      : [controls.value.animate([RISEN, IN_PLACE], {duration: FADE_MS, easing: 'ease-out'})]
    animations = started
    void Promise.allSettled(started.map(animation => animation.finished)).then(() => {
      // A newer animation owns the attribute and the copy now.
      if (animations === started) stop()
    })
  }

  // Before the DOM update: the buttons are still in their old place.
  watch(inAppBar, (toAppBar) => {
    stop()
    before = []
    if (!toAppBar || !controls.value || !canAnimate()) return
    before = measure()
    ghost = createGhost(controls.value)
  }, {flush: 'pre'})
  watch(inAppBar, (toAppBar) => { if (canAnimate()) play(toAppBar) }, {flush: 'post'})
  onBeforeUnmount(stop)
}
