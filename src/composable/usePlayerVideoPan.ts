import {onBeforeUnmount, ref, type Ref} from 'vue'
import type {usePlayerStore} from '@/stores/player'
import {defaultIsIgnoredTarget} from '@/utils/playerSurfaceGestures'
import {clampPan, clampZoom, pinchTransform, type PinchStart} from '@/utils/playerZoom'
import {dragVrView, isVrActive, parseVrMode} from '@/utils/playerVr'

const DRAG_SLOP_PX = 4

type Point = { x: number; y: number }

/**
 * Moving a zoomed picture and pinch-zoom. In a VR video the same drag turns the view, at any zoom.
 * - Mouse: drag with the left button. A drag must not end in the click that toggles pause,
 *   so the click right after a drag is swallowed (capture phase, before the surface click handler).
 * - Touch: one finger drags a zoomed picture, two fingers zoom and move it at the same time.
 */
export function usePlayerVideoPan(
  playerStore: ReturnType<typeof usePlayerStore>,
  size: Ref<{ width: number; height: number }>,
) {
  const panning = ref(false)
  let drag: { id: number; startX: number; startY: number; panX: number; panY: number; yaw: number; pitch: number; moved: boolean } | null = null
  const touches = new Map<number, Point>()
  let pinch: PinchStart | null = null
  let center: Point = {x: 0, y: 0}
  let suppressClick = false
  let suppressTimer: ReturnType<typeof setTimeout> | null = null

  const canDrag = () => playerStore.zoom > 1 || isVrActive(playerStore)
  const currentPan = () => clampPan({x: playerStore.panX, y: playerStore.panY}, playerStore.zoom, size.value)

  const pinchMetrics = () => {
    const [a, b] = [...touches.values()]
    return {
      distance: Math.hypot(a.x - b.x, a.y - b.y),
      mid: {x: (a.x + b.x) / 2 - center.x, y: (a.y + b.y) / 2 - center.y},
    }
  }

  const startPinch = () => {
    drag = null
    const {distance, mid} = pinchMetrics()
    pinch = {zoom: playerStore.zoom, pan: currentPan(), distance, mid}
    panning.value = true
  }

  const startTouchDrag = (id: number, point: Point) => {
    const pan = currentPan()
    drag = {id, startX: point.x, startY: point.y, panX: pan.x, panY: pan.y, yaw: playerStore.vrYaw, pitch: playerStore.vrPitch, moved: false}
  }

  const onWindowMove = (event: PointerEvent) => {
    if (event.pointerType === 'touch' && touches.has(event.pointerId)) {
      touches.set(event.pointerId, {x: event.clientX, y: event.clientY})
      if (pinch && touches.size >= 2) {
        if (isVrActive(playerStore)) {
          const ratio = pinch.distance > 0 ? pinchMetrics().distance / pinch.distance : 1
          playerStore.zoom = clampZoom(pinch.zoom * ratio)
          return
        }
        const result = pinchTransform(pinch, pinchMetrics(), size.value)
        playerStore.zoom = result.zoom
        playerStore.panX = result.pan.x
        playerStore.panY = result.pan.y
        return
      }
    }
    if (!drag || event.pointerId !== drag.id) return
    const dx = event.clientX - drag.startX
    const dy = event.clientY - drag.startY
    if (!drag.moved && Math.hypot(dx, dy) <= DRAG_SLOP_PX) return
    drag.moved = true
    panning.value = true
    const projection = isVrActive(playerStore) ? parseVrMode(playerStore.vrMode) : null
    if (projection) {
      const view = dragVrView(
        {yaw: drag.yaw, pitch: drag.pitch}, dx, dy, size.value.height, playerStore.zoom, projection.coverage,
      )
      playerStore.vrYaw = view.yaw
      playerStore.vrPitch = view.pitch
      return
    }
    const pan = clampPan({x: drag.panX + dx, y: drag.panY + dy}, playerStore.zoom, size.value)
    playerStore.panX = pan.x
    playerStore.panY = pan.y
  }

  const stopListening = () => {
    window.removeEventListener('pointermove', onWindowMove)
    window.removeEventListener('pointerup', onWindowEnd)
    window.removeEventListener('pointercancel', onWindowEnd)
  }

  function onWindowEnd(event: PointerEvent) {
    if (event.pointerType === 'touch' && touches.delete(event.pointerId)) {
      if (pinch) {
        // One finger left after a pinch: it may keep dragging the picture from where it is now.
        pinch = null
        drag = null
        const rest = [...touches.entries()][0]
        if (rest && canDrag()) startTouchDrag(rest[0], rest[1])
        panning.value = false
      }
      if (touches.size === 0) {
        drag = null
        panning.value = false
        stopListening()
      }
      if (drag?.id === event.pointerId) drag = null
      return
    }
    if (!drag || event.pointerId !== drag.id) return
    if (drag.moved) {
      suppressClick = true
      if (suppressTimer) clearTimeout(suppressTimer)
      suppressTimer = setTimeout(() => { suppressClick = false }, 50)
    }
    drag = null
    panning.value = false
    stopListening()
  }

  const listen = () => {
    window.addEventListener('pointermove', onWindowMove)
    window.addEventListener('pointerup', onWindowEnd)
    window.addEventListener('pointercancel', onWindowEnd)
  }

  const onPointerDown = (event: PointerEvent) => {
    if (defaultIsIgnoredTarget(event.target)) return

    if (event.pointerType === 'touch') {
      if (touches.size >= 2) return
      const rect = (event.currentTarget as HTMLElement | null)?.getBoundingClientRect?.()
      if (touches.size === 0) {
        center = rect ? {x: rect.left + rect.width / 2, y: rect.top + rect.height / 2} : {x: 0, y: 0}
        listen()
      }
      touches.set(event.pointerId, {x: event.clientX, y: event.clientY})
      if (touches.size === 2) startPinch()
      else if (canDrag()) startTouchDrag(event.pointerId, {x: event.clientX, y: event.clientY})
      return
    }

    if (event.pointerType !== 'mouse' || event.button !== 0) return
    if (!canDrag()) return
    startTouchDrag(event.pointerId, {x: event.clientX, y: event.clientY})
    listen()
  }

  const onClickCapture = (event: MouseEvent) => {
    if (!suppressClick) return
    suppressClick = false
    event.preventDefault()
    event.stopPropagation()
  }

  onBeforeUnmount(() => {
    stopListening()
    touches.clear()
    if (suppressTimer) clearTimeout(suppressTimer)
  })

  return {panning, onPointerDown, onClickCapture}
}
