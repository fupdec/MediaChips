import {computed, ref} from 'vue'

/**
 * Asks before a form dialog drops unsaved input. Close buttons, Esc and outside clicks go through requestClose();
 * code that has just saved closes the dialog directly. Pass the result to <AppDialog :guard>, or pair it with
 * <DialogUnsaved v-model="confirmOpen" @discard="discard"> in a dialog with its own frame.
 */
export function useUnsavedGuard(opts: {
  /** Plain data of the form; compared as JSON with the state at the last markClean(). */
  snapshot: () => unknown
  close: () => void
  /** While true (e.g. saving) close requests are ignored. */
  busy?: () => boolean
}) {
  const serialize = () => JSON.stringify(opts.snapshot())
  const baseline = ref(serialize())
  const confirmOpen = ref(false)
  const busy = computed(() => opts.busy?.() ?? false)
  const dirty = computed(() => serialize() !== baseline.value)

  /** Call after the form is filled for editing and after a save that keeps the dialog open. */
  function markClean() {
    baseline.value = serialize()
    confirmOpen.value = false
  }

  function requestClose() {
    if (busy.value) return
    if (dirty.value) {
      confirmOpen.value = true
      return
    }
    opts.close()
  }

  function discard() {
    confirmOpen.value = false
    opts.close()
  }

  /** For `@update:model-value` of v-dialog. */
  function onToggle(open: boolean) {
    if (!open) requestClose()
  }

  return {dirty, confirmOpen, busy, markClean, requestClose, discard, onToggle}
}

export type UnsavedGuard = ReturnType<typeof useUnsavedGuard>
