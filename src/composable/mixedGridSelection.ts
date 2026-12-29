import {useFoldersBrowserFocus} from '@/composable/useFoldersBrowserFocus'
import {useItemsStore} from '@/stores/items'
import {useFsBrowseSelection, type SelectedFsEntry, type MixedGridEntry} from '@/stores/fsBrowseSelection'
import {replacePageSelection} from '@/utils/itemsSelectionRange'
import {toggleMarqueeHits} from '@/utils/cardMarquee'

export type MixedGridCursor =
  | {kind: 'media'; id: number}
  | {kind: 'folder'; path: string}
  | {kind: 'pending'; path: string}
export type {MixedGridEntry} from '@/stores/fsBrowseSelection'

let anchor: MixedGridCursor | null = null
export function clearMixedSelectionAnchor() { anchor = null }
function key(entry: MixedGridEntry | MixedGridCursor) {
  return entry.kind === 'media' ? `media:${entry.id}`
    : `${entry.kind === 'folder' ? 'folder' : 'file'}:${entry.path}`
}

function applyEntries(entries: MixedGridEntry[], additive: boolean, trailIds?: number[]) {
  const items = useItemsStore()
  const fs = useFsBrowseSelection()
  const media = entries.filter((entry): entry is Extract<MixedGridEntry, {kind: 'media'}> => entry.kind === 'media')
  items.selectionRevision++
  items.isSelect = true
  items.selection = additive
    ? [...new Set([...items.selection, ...media.map(entry => entry.id)])]
    : replacePageSelection(items.selection, fs.gridEntries.filter((entry): entry is Extract<MixedGridEntry, {kind: 'media'}> => entry.kind === 'media'), media.map(entry => entry.id))
  items.syncSelectionTrail(trailIds ?? media.map(entry => entry.id))
  const fsEntries = entries.filter((entry): entry is SelectedFsEntry => entry.kind !== 'media')
  const pageKeys = new Set(fs.gridEntries.map(key))
  fs.setSelectedEntries([
    ...fs.selectedEntries.filter(entry => additive || !pageKeys.has(key(entry))),
    ...fsEntries,
  ])
}

/** Live marquee on the folder browser: replace this grid, or invert hits against the drag baseline. */
export function applyMixedMarqueeSelection(
  hits: MixedGridEntry[],
  baselineMedia: number[],
  baselineFs: SelectedFsEntry[],
  toggle = false,
  touchOrder: MixedGridEntry[] = hits,
) {
  const items = useItemsStore()
  const fs = useFsBrowseSelection()
  const pageMedia = fs.gridEntries.filter((entry): entry is Extract<MixedGridEntry, {kind: 'media'}> => entry.kind === 'media')
  const hitMedia = hits.filter((entry): entry is Extract<MixedGridEntry, {kind: 'media'}> => entry.kind === 'media')
  const hitFs = hits.filter((entry): entry is SelectedFsEntry => entry.kind !== 'media')
  items.selectionRevision++
  items.selection = toggle
    ? toggleMarqueeHits(baselineMedia, hitMedia.map(entry => entry.id))
    : replacePageSelection(baselineMedia, pageMedia, hitMedia.map(entry => entry.id))
  if (toggle) {
    const hitKeys = new Set(hitFs.map(key))
    const baselineKeys = new Set(baselineFs.map(key))
    fs.setSelectedEntries([
      ...baselineFs.filter(entry => !hitKeys.has(key(entry))),
      ...hitFs.filter(entry => !baselineKeys.has(key(entry))),
    ])
  } else {
    const pageKeys = new Set(fs.gridEntries.map(key))
    fs.setSelectedEntries([
      ...baselineFs.filter(entry => !pageKeys.has(key(entry))),
      ...hitFs,
    ])
  }
  if (items.selection.length > 0 || fs.selectedEntries.length > 0) items.isSelect = true
  items.syncSelectionTrail(
    touchOrder
      .filter((entry): entry is Extract<MixedGridEntry, {kind: 'media'}> => entry.kind === 'media')
      .map(entry => entry.id),
  )
  focusMixedMarqueeHit(touchOrder[touchOrder.length - 1] ?? hits[hits.length - 1])
}

/** Put the selection cursor on the last tile the rectangle touched. */
function focusMixedMarqueeHit(hit: MixedGridEntry | undefined) {
  if (!hit) return
  const items = useItemsStore()
  const focus = useFoldersBrowserFocus()
  if (hit.kind === 'media') {
    items.selected_last = hit.id
    items.selectionAnchor = hit.id
    focus.setFocus({kind: 'media', id: hit.id})
    return
  }
  items.selected_last = null
  items.selectionAnchor = null
  focus.setFocus(hit.kind === 'folder'
    ? {kind: 'folder', path: hit.path}
    : {kind: 'pending', path: hit.path})
}

export function selectAllMixedGridEntries() {
  const fs = useFsBrowseSelection()
  applyEntries(fs.gridEntries, true)
  useItemsStore().resetSelectionAnchor()
  clearMixedSelectionAnchor()
}

export function extendMixedGridSelection(from: MixedGridCursor, to: MixedGridCursor, additive = false) {
  const entries = useFsBrowseSelection().gridEntries
  if (!anchor || !entries.some(entry => key(entry) === key(anchor!))) anchor = from
  let start = entries.findIndex(entry => key(entry) === key(anchor!))
  const end = entries.findIndex(entry => key(entry) === key(to))
  if (end < 0) return
  if (start < 0) { start = end; anchor = to }
  const slice = entries.slice(Math.min(start, end), Math.max(start, end) + 1)
  const toward = start <= end ? slice : [...slice].reverse()
  applyEntries(
    slice,
    additive,
    toward
      .filter((entry): entry is Extract<MixedGridEntry, {kind: 'media'}> => entry.kind === 'media')
      .map(entry => entry.id),
  )
  useFoldersBrowserFocus().setFocus(to)
  if (to.kind === 'media') useItemsStore().selected_last = to.id
}

export function toggleMixedGridSelection(cursor: MixedGridCursor, event?: MouseEvent | null) {
  const items = useItemsStore()
  if (event?.shiftKey) {
    extendMixedGridSelection(anchor ?? cursor, cursor, event.ctrlKey || event.metaKey)
  } else {
    anchor = cursor
    if (cursor.kind === 'media') items.toggleSelect(null, {id: cursor.id})
    else {
      const entry = useFsBrowseSelection().gridEntries.find(entry => key(entry) === key(cursor))
      if (!entry || entry.kind === 'media') return
      items.isSelect = true
      items.selectionRevision++
      useFsBrowseSelection().toggleSelected(entry)
    }
  }
  if (cursor.kind === 'media') items.selected_last = cursor.id
  useFoldersBrowserFocus().setFocus(cursor)
}
