import type {ContextMenuEntry} from '@/types/stores'
import {selectionBarMinimal, type SelectionBarMode} from './selectionBarLayout'

export function selectionBarHidesSecondary(mode: SelectionBarMode, phone: boolean): boolean {
  return phone || selectionBarMinimal(mode)
}

/** Full labels for commands that left the header, kept ahead of the card menu. */
export function selectionOverflowLead(options: {
  hideSecondary: boolean
  selectVisible: string
  selectAll: string
  onSelectVisible: () => void
  onSelectAll: () => void
}): ContextMenuEntry[] {
  if (!options.hideSecondary) return []
  return [
    {type: 'item', name: options.selectVisible, icon: 'select-group', action: options.onSelectVisible},
    {type: 'item', name: options.selectAll, icon: 'select-all', action: options.onSelectAll},
    {type: 'divider'},
  ]
}

/** Keep delete in its own group at the end of the phone menu. */
export function selectionOverflowDelete(options: {
  hideDelete: boolean
  alreadyListed: boolean
  name: string
  disabled: boolean
  action: () => void
}): ContextMenuEntry[] {
  if (!options.hideDelete || options.alreadyListed) return []
  return [
    {type: 'divider'},
    {type: 'item', name: options.name, icon: 'delete', color: 'red', disabled: options.disabled, action: options.action},
  ]
}
