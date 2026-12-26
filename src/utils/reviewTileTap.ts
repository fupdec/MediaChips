interface ReviewTileTap {
  pointerType: string
  /** The clip of this very tile is already on. */
  clipOn: boolean
  /** The video has no clips to show in tiles. */
  clipsUnavailable: boolean
}

/**
 * A finger has no hover: browsers send `mouseenter` right before the click of the same tap, so by
 * the click the tile always looks hovered. Decide on pointerdown, before those emulated events.
 */
export function tapOnlyStartsClip({pointerType, clipOn, clipsUnavailable}: ReviewTileTap): boolean {
  return pointerType === 'touch' && !clipOn && !clipsUnavailable
}
