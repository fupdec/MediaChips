import {SELECTION_PILE_BEHIND_LIMIT} from '@/utils/selectionPile'

/** Front card plus the shared pile of cards behind it. */
export const INSPECTOR_SELECTION_STACK_LIMIT = SELECTION_PILE_BEHIND_LIMIT + 1

export interface InspectorSelectionStack {
  /** Cards to render, capped at the stack limit. */
  visible: number
  /** Selected items hidden behind the pile. */
  extra: number
}

/** How many sticker cards to pile in the inspector for a multi-selection. */
export function inspectorSelectionStack(count: number): InspectorSelectionStack {
  const total = Number.isFinite(count) ? Math.max(0, Math.floor(count)) : 0
  const visible = Math.min(total, INSPECTOR_SELECTION_STACK_LIMIT)
  return {visible, extra: Math.max(0, total - visible)}
}
