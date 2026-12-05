export interface HighlightSegment {
  text: string
  match: boolean
}

/**
 * Split `text` into plain / matched pieces for every case-insensitive
 * occurrence of `query` (trimmed). Returns one plain segment when there is
 * nothing to highlight, so templates can always iterate the result.
 */
export function splitHighlightSegments(
  text: string | null | undefined,
  query: string | null | undefined,
): HighlightSegment[] {
  const source = String(text ?? '')
  const needle = String(query ?? '').trim().toLowerCase()
  if (!source) return []

  const haystack = source.toLowerCase()
  // Some characters change length when lower-cased (e.g. 'İ'); indices would
  // drift, so skip highlighting rather than mark the wrong letters.
  if (!needle || haystack.length !== source.length) {
    return [{text: source, match: false}]
  }

  const segments: HighlightSegment[] = []
  let from = 0
  let index = haystack.indexOf(needle, from)
  while (index !== -1) {
    if (index > from) segments.push({text: source.slice(from, index), match: false})
    segments.push({text: source.slice(index, index + needle.length), match: true})
    from = index + needle.length
    index = haystack.indexOf(needle, from)
  }
  if (from < source.length) segments.push({text: source.slice(from), match: false})
  return segments
}
