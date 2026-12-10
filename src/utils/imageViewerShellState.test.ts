import {describe, expect, it} from 'vitest'
import {
  clearStashedViewImage,
  ensureImageViewerMounted,
  shouldMountImageViewer,
  stashViewImage,
  takeStashedViewImage,
} from './imageViewerShellState'

describe('imageViewerShellState', () => {
  it('arms the mount flag and hands the payload to the first consumer', () => {
    clearStashedViewImage()
    shouldMountImageViewer.value = false
    const payload = {sources: [{src: '/x.png', name: 'x.png'}]}
    stashViewImage(payload)
    expect(shouldMountImageViewer.value).toBe(true)
    expect(takeStashedViewImage()).toBe(payload)
    expect(takeStashedViewImage()).toBeNull()
  })

  it('ensureImageViewerMounted alone is enough for a later open', () => {
    shouldMountImageViewer.value = false
    ensureImageViewerMounted()
    expect(shouldMountImageViewer.value).toBe(true)
  })
})
