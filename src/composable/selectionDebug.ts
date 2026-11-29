/**
 * Opt-in diagnostics for "selection got reset" reports. Enabled automatically in dev builds,
 * or in any build with `localStorage.setItem('mc:debug-selection', '1')` (reload afterwards).
 */
const STORAGE_KEY = 'mc:debug-selection'

export function isSelectionDebugEnabled(): boolean {
  try {
    if (import.meta.env?.DEV) return true
    return globalThis.localStorage?.getItem(STORAGE_KEY) === '1'
  } catch {
    return false
  }
}

export interface SelectionChange {
  before: number[]
  after: number[]
}

/** Describes a change; returns null when nothing was removed or added. */
export function describeSelectionChange({before, after}: SelectionChange) {
  const afterSet = new Set(after)
  const beforeSet = new Set(before)
  const removed = before.filter(id => !afterSet.has(id))
  const added = after.filter(id => !beforeSet.has(id))
  if (!removed.length && !added.length) return null
  return {
    from: before.length,
    to: after.length,
    removed: removed.length,
    added: added.length,
    removedSample: removed.slice(0, 10),
    // A drop to zero is the "reset" symptom; make it easy to grep.
    cleared: before.length > 0 && after.length === 0,
  }
}

export function logSelectionChange(change: SelectionChange, context: Record<string, unknown> = {}) {
  const info = describeSelectionChange(change)
  if (!info) return
  // Stack shows which store action / handler replaced the selection.
  const stack = new Error('selection changed').stack?.split('\n').slice(2, 30).join('\n')
  // console.debug is hidden by DevTools' default level filter, so use info.
  const log = info.cleared || info.removed > 1 ? console.warn : console.info
  log('[selection]', info, context, '\n' + stack)
}
