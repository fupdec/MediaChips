import type {ItemContextMenuEntry} from '@/types/itemsPage'

const isDivider = (entry: ItemContextMenuEntry) => entry.type === 'divider'

/**
 * Menus are assembled from optional groups separated by dividers, so a group that turns out empty for a given media
 * type, build variant or selection leaves stray dividers behind. Drop leading, trailing and repeated dividers, also
 * inside submenus, instead of guarding every push.
 */
export function normalizeMenuDividers(entries: ItemContextMenuEntry[]): ItemContextMenuEntry[] {
  const out: ItemContextMenuEntry[] = []
  for (const entry of entries) {
    if (isDivider(entry)) {
      if (out.length && !isDivider(out[out.length - 1])) out.push(entry)
      continue
    }
    out.push(Array.isArray(entry.menu) ? {...entry, menu: normalizeMenuDividers(entry.menu)} : entry)
  }
  while (out.length && isDivider(out[out.length - 1])) out.pop()
  return out
}

/** Joins menu groups with one divider between the non-empty ones. */
export function joinMenuGroups(groups: ItemContextMenuEntry[][]): ItemContextMenuEntry[] {
  const out: ItemContextMenuEntry[] = []
  for (const group of groups) {
    if (!group.length) continue
    if (out.length) out.push({type: 'divider'})
    out.push(...group)
  }
  return out
}
