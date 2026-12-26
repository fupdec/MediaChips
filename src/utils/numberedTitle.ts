// Keep the last number visible without changing the virtual row height.
// Ignore digits in extensions such as .mp4.
export function splitNumberedTitle(title: string) {
  const stem = title.replace(/\.[a-z][a-z0-9]{1,5}$/i, '')
  const end = stem.search(/[^0-9]*$/)
  if (!end) return null
  const prefix = stem.slice(0, end).replace(/[0-9]+$/, '')
  if (!prefix) return null
  return {prefix, number: title.slice(prefix.length, end), suffix: title.slice(end)}
}
