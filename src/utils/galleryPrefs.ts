const KEY = 'galleries.tagImagesWithPerformers'

/** Whether linking performers to a gallery (or adding images to it) also tags the images. On by default. */
export function getTagImagesPref(): boolean {
  try {
    return localStorage.getItem(KEY) !== '0'
  } catch {
    return true
  }
}

export function setTagImagesPref(value: boolean): void {
  try {
    localStorage.setItem(KEY, value ? '1' : '0')
  } catch {
    // Private mode or blocked storage: the preference just does not persist.
  }
}
