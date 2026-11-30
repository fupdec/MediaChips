/** Pause after which the typed prefix starts over (same feel as Explorer / Finder). */
export const TYPEAHEAD_RESET_MS = 1000

export type TypeaheadState = {
  buffer: string
  at: number
}

export function createTypeaheadState(): TypeaheadState {
  return {buffer: '', at: 0}
}

/** Printable single character that should feed type-ahead (never Space on an empty buffer: it plays/toggles). */
export function typeaheadChar(event: {
  key: string
  ctrlKey?: boolean
  metaKey?: boolean
  altKey?: boolean
}, bufferActive: boolean): string | null {
  if (event.ctrlKey || event.metaKey || event.altKey) return null
  // event.key is layout-aware, so Cyrillic and other alphabets work.
  if ([...event.key].length !== 1) return null
  if (event.key === ' ' && !bufferActive) return null
  if (event.key.trim() === '' && event.key !== ' ') return null
  return event.key
}

function norm(value: string): string {
  return value.toLocaleLowerCase()
}

/**
 * Next buffer after a key press. A pause longer than `TYPEAHEAD_RESET_MS` starts a new word.
 */
export function pushTypeaheadChar(state: TypeaheadState, char: string, now: number): TypeaheadState {
  const fresh = now - state.at > TYPEAHEAD_RESET_MS
  return {buffer: (fresh ? '' : state.buffer) + char, at: now}
}

/**
 * Index of the entry to focus for the typed prefix.
 * - A repeated single letter ("aaa") cycles through entries starting with it.
 * - Otherwise the search starts at the current entry, so extending the word keeps the focus in place.
 */
export function findTypeaheadMatch(
  names: readonly string[],
  buffer: string,
  currentIndex: number,
): number {
  if (!buffer || !names.length) return -1
  const needle = norm(buffer)
  const lowered = names.map(norm)
  const first = [...needle][0]
  const repeated = [...needle].length > 1 && [...needle].every((c) => c === first)
  const prefix = repeated ? first : needle
  const start = repeated ? currentIndex + 1 : Math.max(0, currentIndex)

  for (let step = 0; step < names.length; step++) {
    const index = (start + step) % names.length
    if (lowered[index].startsWith(prefix)) return index
  }
  return -1
}
