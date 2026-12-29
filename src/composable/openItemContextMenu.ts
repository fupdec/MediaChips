import useItemContextMenu, {type ItemContextMenuOptions} from '@/composable/ItemContextMenu'
import {useContextMenu} from '@/stores/contextMenu'
import {useItemsStore} from '@/stores/items'
import {anchorRectFromEvent, tagCardMenuFields} from '@/components/app/contextMenuDetail'
import type {ContextMenuEntry, MediaItem, Meta} from '@/types/stores'
import type {PageItem} from '@/utils/pageItem'

/**
 * Opens the library item context menu for a single card (home widgets, search).
 * Safe to call from event handlers — same pattern as Item.vue / GlobalSearch.
 */
export function openItemContextMenu(
  event: MouseEvent,
  item: PageItem,
  type: 'media' | 'tag',
  meta: Meta | null | undefined = null,
  isFileExists = true,
  options: ItemContextMenuOptions = {},
) {
  event.preventDefault()
  event.stopPropagation()
  // Tags show their card next to the menu; read the clicked element before anything else.
  const tagCard = type === 'tag' ? tagCardMenuFields(event, item, meta?.id) : {}
  const mediaCard = type === 'media'
    ? {detailMedia: item as MediaItem, anchorRect: anchorRectFromEvent(event)}
    : {}

  const {getContextMenu} = useItemContextMenu(
    item,
    type,
    meta,
    isFileExists,
    null,
    {singleItem: true, ...options},
  )

  useContextMenu().showContextMenu({
    content: getContextMenu() as ContextMenuEntry[],
    x: event.clientX,
    y: event.clientY,
    tagMeta: meta,
    targetItemId: Number(item.id) || null,
    ...tagCard,
    ...mediaCard,
  })
}

/**
 * Opens the selection context menu for the inspector sticker pile.
 * The pile already is the multi-selection, so the menu acts on every selected card.
 */
export function openSelectionPileContextMenu(
  event: MouseEvent,
  item: PageItem,
  type: 'media' | 'tag',
  meta: Meta | null | undefined = null,
  isFileExists = true,
) {
  event.preventDefault()
  event.stopPropagation()

  const itemsStore = useItemsStore()
  const {getContextMenu} = useItemContextMenu(
    item,
    type,
    meta,
    isFileExists,
    null,
  )

  useContextMenu().showContextMenu({
    content: getContextMenu() as ContextMenuEntry[],
    selectionCount: itemsStore.selection.length > 1 ? itemsStore.selection.length : 0,
    x: event.clientX,
    y: event.clientY,
    tagMeta: meta,
  })
}
