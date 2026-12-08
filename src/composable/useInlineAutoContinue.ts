import {computed, nextTick, toValue, type MaybeRefOrGetter, type Ref} from 'vue'
import {
  findFieldTextInput,
  findInlineContinuation,
  isCaretAtValueEnd,
  isInlineContinueAcceptKey,
  planSelectedContinuation,
  INLINE_AUTO_CONTINUE_MIN_PREFIX,
} from '@/utils/inlineAutoContinue'

export type UseInlineAutoContinueOptions = {
  /** Current field text (typed part only — ghost is not written until accepted). */
  query: Ref<string>
  /** Ordered suggestion strings; earlier entries win. */
  candidates: MaybeRefOrGetter<readonly string[]>
  enabled?: MaybeRefOrGetter<boolean>
  minPrefix?: number
  prefer?: 'first' | 'shortest'
  /** Optional input used to verify caret-at-end before accepting. */
  inputEl?: MaybeRefOrGetter<HTMLInputElement | null | undefined>
}

/**
 * Ghost-text style inline continuation for search/filter fields.
 * Keeps the bound query as typed text; callers render `ghostSuffix` and call
 * `tryAcceptKeydown` from the field's keydown handler (ArrowRight / End).
 */
export function useInlineAutoContinue(options: UseInlineAutoContinueOptions) {
  const minPrefix = options.minPrefix ?? INLINE_AUTO_CONTINUE_MIN_PREFIX
  const prefer = options.prefer ?? 'first'

  const match = computed(() => {
    if (toValue(options.enabled) === false) return null
    return findInlineContinuation(options.query.value, toValue(options.candidates), {minPrefix, prefer})
  })

  const ghostSuffix = computed(() => match.value?.suffix ?? '')
  const completion = computed(() => match.value?.completion ?? '')
  const hasContinuation = computed(() => Boolean(ghostSuffix.value))

  function accept(): boolean {
    const next = match.value
    if (!next) return false
    options.query.value = next.completion
    return true
  }

  /**
   * Accept on ArrowRight/End when the caret is at the end and a ghost exists.
   * Returns true when the event was handled (caller should preventDefault).
   */
  function tryAcceptKeydown(event: KeyboardEvent): boolean {
    if (event.isComposing) return false
    if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return false
    if (!isInlineContinueAcceptKey(event.key)) return false
    if (!hasContinuation.value) return false

    const el = toValue(options.inputEl) ?? (event.target instanceof HTMLInputElement ? event.target : null)
    if (!isCaretAtValueEnd(el)) return false

    if (!accept()) return false
    event.preventDefault()
    return true
  }

  return {
    ghostSuffix,
    completion,
    hasContinuation,
    accept,
    tryAcceptKeydown,
  }
}

/**
 * Combobox-style continuation for Vuetify text fields: write the completion and
 * select the suffix so the next keystroke replaces it. Returns the value to bind.
 */
export function applySelectedAutoContinue(
  previous: string,
  next: string,
  candidates: readonly string[],
  inputRoot?: ParentNode | null,
  options?: {minPrefix?: number; prefer?: 'first' | 'shortest'},
): string {
  const plan = planSelectedContinuation(next, candidates, {
    minPrefix: options?.minPrefix,
    prefer: options?.prefer,
    wasDeleting: next.length < previous.length,
  })
  if (!plan) return next
  void nextTick(() => {
    const input = findFieldTextInput(inputRoot)
    if (!input) return
    input.setSelectionRange(plan.selectFrom, plan.value.length)
  })
  return plan.value
}
