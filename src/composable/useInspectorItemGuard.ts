import {computed, onScopeDispose, ref, shallowRef, watch} from 'vue'
import {useFoldersBrowserFocus} from '@/composable/useFoldersBrowserFocus'
import {useFsBrowseSelection} from '@/stores/fsBrowseSelection'
import {useItemsStore} from '@/stores/items'
import {registerLeaveCheck} from '@/utils/leaveCheck'

/**
 * Decides what the inspector shows: one item or the bulk editor. It normally follows the selection, but while
 * the form has unsaved edits it stays where it is and asks first. Selection is changed from many places
 * (clicks, hotkeys, folders, select mode, filters), so the check sits here instead of in each of them.
 * Leaving the list goes through the same question, see leaveCheck.ts.
 */
export function useInspectorItemGuard(opts: {
  hasUnsavedEdits: () => boolean
  discardEdits: () => void
  /** The question waits for a running save: if it succeeds, there is nothing to ask. */
  saving: () => boolean
}) {
  const items = useItemsStore()
  const fs = useFsBrowseSelection()
  const {focused: foldersFocus, setFocus} = useFoldersBrowserFocus()

  const readTarget = () => {
    const multi = items.isSelect && items.selection.length > 1
    return {
      multi,
      id: multi ? null : items.selection[0] ?? items.selected_last ?? null,
      // Media and tag ids overlap, so an item can be kept only within its own list. Filters do not matter.
      list: JSON.stringify([items.type, items.environment]),
    }
  }
  const readSelection = () => ({
    selection: [...items.selection],
    selectionTrail: [...items.selectionTrail],
    selectedLast: items.selected_last,
    anchor: items.selectionAnchor,
    isSelect: items.isSelect,
    fsEntries: fs.selectedEntries,
    foldersFocus: foldersFocus.value,
  })

  const target = computed(readTarget)
  const shown = shallowRef(readTarget())
  /** The selection has moved away from the shown item and waits for the answer. */
  const pending = ref(false)
  /** Selection that belongs to the shown item, put back when the user keeps editing. */
  let settled = readSelection()
  /** Deleted since then: there is nothing to save such edits to. */
  const removed = shallowRef(new Set<number>())
  const leaving = shallowRef<((leave: boolean) => void) | null>(null)

  items.$onAction(({name, args}) => {
    if (name === 'removeItem') removed.value = new Set([...removed.value, Number(args[0])])
  })

  const isLeft = (id: number) => !removed.value.has(Number(id))

  const hasEditsToKeep = () => {
    const {id, multi, list} = shown.value
    if (list !== target.value.list) return false
    if (multi ? !settled.selection.some(isLeft) : id == null || !isLeft(id)) return false
    return opts.hasUnsavedEdits()
  }

  function answerLeaving(leave: boolean) {
    const answer = leaving.value
    leaving.value = null
    answer?.(leave)
  }

  function follow() {
    const {id, multi, list} = target.value
    const current = shown.value
    // The watcher below reads these refs, so equal values must not trigger it again.
    if (id !== current.id || multi !== current.multi || list !== current.list) shown.value = target.value
    if (removed.value.size) removed.value = new Set()
    settled = readSelection()
    pending.value = false
  }

  watch(() => {
    const {id, multi} = target.value
    const moved = id !== shown.value.id || multi !== shown.value.multi
    const unsaved = hasEditsToKeep()
    return [moved && unsaved, Boolean(leaving.value) && !unsaved, target.value, readSelection()] as const
  }, ([ask, canLeave]) => {
    if (ask) pending.value = true
    else follow()
    if (canLeave) answerLeaving(true)
  })

  function confirmLeave(): boolean | Promise<boolean> {
    if (!hasEditsToKeep()) return true
    answerLeaving(false)
    return new Promise(resolve => { leaving.value = resolve })
  }

  const unregister = registerLeaveCheck(confirmLeave)
  onScopeDispose(() => {
    unregister()
    answerLeaving(true)
  })

  function keepEditing() {
    if (pending.value) {
      items.selectionRevision++
      items.selection = settled.selection.filter(isLeft)
      items.selectionTrail = settled.selectionTrail.filter(isLeft)
      items.selected_last = settled.selectedLast
      items.selectionAnchor = settled.anchor
      items.isSelect = settled.isSelect
      // Entries hidden by a new folder filter must not come back as an invisible selection.
      const visible = new Set(fs.gridEntries.map(entry => entry.kind === 'media' ? '' : entry.path))
      fs.setSelectedEntries(settled.fsEntries.filter(entry => visible.has(entry.path)))
      setFocus(settled.foldersFocus)
      pending.value = false
    }
    answerLeaving(false)
  }

  function discard() {
    if (!pending.value && !leaving.value) return
    opts.discardEdits()
    follow()
    answerLeaving(true)
  }

  return {
    shown,
    askOpen: computed(() => (pending.value || Boolean(leaving.value)) && !opts.saving()),
    keepEditing,
    discard,
  }
}
