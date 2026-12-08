/** Minimum typed characters before a ghost continuation appears. */
export const INLINE_AUTO_CONTINUE_MIN_PREFIX = 1

export type InlineContinuation = {
  /** Full candidate string (preferred casing). */
  completion: string
  /** Text after the typed prefix; empty when nothing to suggest. */
  suffix: string
}

function normalize(value: string): string {
  return value.toLocaleLowerCase()
}

/**
 * Pick the best prefix continuation from ordered candidates.
 * Matching is case-insensitive; the returned completion keeps the candidate's casing.
 * - `prefer: 'first'` (default): first match wins — use for recent-first lists.
 * - `prefer: 'shortest'`: shortest match wins; earlier entries break ties.
 */
export function findInlineContinuation(
  query: string,
  candidates: readonly string[],
  options?: {minPrefix?: number; prefer?: 'first' | 'shortest'},
): InlineContinuation | null {
  const minPrefix = options?.minPrefix ?? INLINE_AUTO_CONTINUE_MIN_PREFIX
  const prefer = options?.prefer ?? 'first'
  if (!query || query.length < minPrefix) return null
  // Completions only for a plain typed prefix (no leading spaces mid-edit).
  if (query !== query.trimStart()) return null

  const needle = normalize(query)
  let best: InlineContinuation | null = null

  for (const raw of candidates) {
    const candidate = String(raw ?? '').trim()
    if (!candidate) continue
    const lower = normalize(candidate)
    if (lower === needle) continue
    if (!lower.startsWith(needle)) continue
    const suffix = candidate.slice(query.length)
    if (!suffix) continue
    if (prefer === 'first') {
      return {completion: candidate, suffix}
    }
    if (!best || candidate.length < best.completion.length) {
      best = {completion: candidate, suffix}
    }
  }

  return best
}

/** True when the caret is at the end of the value (no selection). */
export function isCaretAtValueEnd(
  el: Pick<HTMLInputElement, 'selectionStart' | 'selectionEnd' | 'value'> | null | undefined,
): boolean {
  if (!el) return false
  const start = el.selectionStart
  const end = el.selectionEnd
  if (start == null || end == null) return false
  if (start !== end) return false
  return start === el.value.length
}

/**
 * Keys that accept the ghost suffix when the caret is at the end.
 * Tab is the primary accept key (Global Search; Shift+Tab is reserved for mode switch);
 * ArrowRight / End also work.
 */
export function isInlineContinueAcceptKey(key: string): boolean {
  return key === 'Tab' || key === 'ArrowRight' || key === 'End'
}

export type SelectedContinuation = {
  value: string
  selectFrom: number
}

/**
 * Fill the completion into the field and select the untyped suffix so further
 * typing replaces it (classic combobox / Explorer behaviour). Skip when the
 * user is deleting text.
 */
export function planSelectedContinuation(
  typed: string,
  candidates: readonly string[],
  options?: {minPrefix?: number; wasDeleting?: boolean; prefer?: 'first' | 'shortest'},
): SelectedContinuation | null {
  if (options?.wasDeleting) return null
  const match = findInlineContinuation(typed, candidates, {
    minPrefix: options?.minPrefix,
    prefer: options?.prefer,
  })
  if (!match) return null
  return {value: match.completion, selectFrom: typed.length}
}

/** Native text input inside a Vuetify field or a plain input host. */
export function findFieldTextInput(root: ParentNode | EventTarget | null | undefined): HTMLInputElement | null {
  if (!root) return null
  if (root instanceof HTMLInputElement) return root
  if (root instanceof Element) {
    return root.querySelector('input:not([type="hidden"])')
  }
  return null
}
