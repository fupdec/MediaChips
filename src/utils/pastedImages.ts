/** Leave normal text pastes and events already handled by an image editor alone. */
export function takePastedImages(event: ClipboardEvent): File[] {
  if (event.defaultPrevented) return []
  const images = Array.from(event.clipboardData?.files ?? []).filter(file => file.type.startsWith('image/'))
  if (images.length) event.preventDefault()
  return images
}
