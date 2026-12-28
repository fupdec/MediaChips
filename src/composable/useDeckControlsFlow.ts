import {onBeforeUnmount, watch, type Ref} from 'vue'

const DURATION_MS = 200
/** Within the padding of the deck header and the app bar: both clip whatever leaves them. */
const SHIFT_PX = 8
const IN_PLACE: Keyframe = {opacity: 1, transform: 'translateY(0px)'}
const ABOVE: Keyframe = {opacity: 0, transform: `translateY(${-SHIFT_PX}px)`}
const BELOW: Keyframe = {opacity: 0, transform: `translateY(${SHIFT_PX}px)`}
const TIMING: KeyframeAnimationOptions = {duration: DURATION_MS, easing: 'ease-out'}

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
 * Animates the buttons changing hands between the control deck and the app bar. They leave the deck
 * straight up, fading out, and fade in from below in the app bar; back in the deck they come down.
 */
export function useDeckControlsFlow(
  inAppBar: Readonly<Ref<boolean>>,
  controls: Ref<HTMLElement | null>,
  /** Empty block that stands in the deck for the buttons while they are in the app bar. */
  placeholder: Ref<HTMLElement | null>,
) {
  let ghost: HTMLElement | null = null
  let animations: Animation[] = []

  function stop() {
    for (const animation of animations) animation.cancel()
    animations = []
    ghost?.remove()
    ghost = null
  }

  function play(toAppBar: boolean) {
    if (!controls.value) return
    const started = [controls.value.animate([toAppBar ? BELOW : ABOVE, IN_PLACE], TIMING)]
    if (ghost && placeholder.value) {
      placeholder.value.append(ghost)
      started.push(ghost.animate([IN_PLACE, ABOVE], {...TIMING, fill: 'forwards'}))
    }
    animations = started
    void Promise.allSettled(started.map(animation => animation.finished)).then(() => {
      // A newer animation owns the copy now.
      if (animations === started) stop()
    })
  }

  // Before the DOM update: the buttons are still in their old place.
  watch(inAppBar, (toAppBar) => {
    stop()
    if (toAppBar && controls.value && canAnimate()) ghost = createGhost(controls.value)
  }, {flush: 'pre'})
  watch(inAppBar, (toAppBar) => { if (canAnimate()) play(toAppBar) }, {flush: 'post'})
  onBeforeUnmount(stop)
}
