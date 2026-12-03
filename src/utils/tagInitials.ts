export function getTagInitials(name: string | null | undefined): string {
  const words = String(name ?? '').trim().split(/\s+/).filter(Boolean)
  const letters = words.length > 1
    ? [words[0], words[words.length - 1]].map(w => Array.from(w)[0])
    : Array.from(words[0] ?? '').slice(0, 2)
  return letters.join('').toUpperCase() || '?'
}
