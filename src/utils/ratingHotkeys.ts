/** 1–5 (with or without Shift) sets a rating; Shift + 0 clears it. */
export function resolveRatingHotkey(event: KeyboardEvent): number | null {
  if (event.ctrlKey || event.metaKey || event.altKey || event.isComposing) return null
  const match = /^(?:Digit|Numpad)([0-5])$/.exec(event.code)
  if (!match) return null
  const rating = Number(match[1])
  if (event.shiftKey) return rating
  // Plain 0 in the player resets the picture.
  return rating > 0 ? rating : null
}

export function ratingStars(rating: number): string {
  return '★'.repeat(rating) + '☆'.repeat(5 - rating)
}
