const KEY = 'tags.cardPhotoSlideshow'

/** Whether tag cards cycle through the tag's photos while hovered. On by default. */
export function getCardSlideshowPref(): boolean {
  try {
    return localStorage.getItem(KEY) !== '0'
  } catch {
    return true
  }
}

export function setCardSlideshowPref(value: boolean): void {
  try {
    localStorage.setItem(KEY, value ? '1' : '0')
  } catch {
    // Storage blocked: the preference just does not persist.
  }
}
