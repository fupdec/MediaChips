import {inspectorSelectionPileIds} from '@/utils/inspectorSelectionStack'
import {normalizeSessionFocusTag, type SessionFocusTag} from '@/stores/sessionFocus'

/** Dragging a selected card carries the whole multi-selection; an unselected card stays alone. */
export function isMultiSelectionDrag(
  draggedId: number,
  selection: readonly number[],
): boolean {
  const id = Number(draggedId)
  if (!Number.isFinite(id) || selection.length < 2) return false
  return selection.some(entry => Number(entry) === id)
}

/**
 * Ids the drag should carry, farthest-first like the inspector pile.
 * A card outside a multi-selection still drags only itself.
 */
export function selectionDragIds(
  draggedId: number,
  selection: readonly number[],
  selectedLast?: number | null,
  trail?: readonly number[] | null,
): number[] {
  const id = Number(draggedId)
  if (!Number.isFinite(id) || id <= 0) return []
  if (!isMultiSelectionDrag(id, selection)) return [id]
  return inspectorSelectionPileIds(
    [...selection],
    selectedLast,
    selection.length,
    trail ? [...trail] : null,
  )
}

export interface SelectionDragTagSource {
  id?: number
  name?: string | null
  metaId?: number | null
  color?: string | null
}

/** Session-focus tags for a multi-card drag, skipping items the lookup cannot resolve. */
export function sessionFocusTagsFromIds(
  ids: readonly number[],
  lookup: (id: number) => SelectionDragTagSource | null | undefined,
  fallbackMetaId?: number | null,
  icon?: string | null,
): SessionFocusTag[] {
  const tags: SessionFocusTag[] = []
  const seen = new Set<number>()
  for (const raw of ids) {
    const id = Number(raw)
    if (!Number.isFinite(id) || id <= 0 || seen.has(id)) continue
    seen.add(id)
    const item = lookup(id)
    const tag = normalizeSessionFocusTag({
      tagId: id,
      metaId: Number(item?.metaId ?? fallbackMetaId),
      name: String(item?.name || '').trim() || `Tag ${id}`,
      icon: icon ?? null,
      color: item?.color ?? null,
    })
    if (tag) tags.push(tag)
  }
  return tags
}
