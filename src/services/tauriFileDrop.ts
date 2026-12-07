/**
 * OS file drops in the Tauri shell.
 *
 * Tauri takes file drops away from the webview and reports them as native
 * events with real filesystem paths (`src-tauri/src/shell.rs#forward_drag_drop`,
 * channel `nativeFileDrag`). This replays them as DOM `dragenter` / `dragover`
 * / `dragleave` / `drop` events at the cursor, so the existing drop zones work
 * unchanged, and keeps the dropped paths for `collectDroppedPaths` (the same
 * role Electron's preload `takeDroppedFilePaths` plays).
 */
import {getTauriShellAPI} from '@/services/tauriShell'

export type NativeFileDrag =
  | {type: 'enter'; paths: string[]; x: number; y: number}
  | {type: 'over'; x: number; y: number}
  | {type: 'drop'; paths: string[]; x: number; y: number}
  | {type: 'leave'}

let pendingPaths: string[] = []

/** Paths of the drop being dispatched right now; empty afterwards. */
export function takeTauriDroppedPaths(): string[] {
  const paths = pendingPaths
  pendingPaths = []
  return paths
}

function baseName(path: string): string {
  return path.replace(/[/\\]+$/, '').split(/[/\\]/).pop() || path
}

/** A DataTransfer that looks like a file drag (`Files` type, one entry per path). */
function fileTransfer(paths: string[]): DataTransfer | null {
  if (typeof DataTransfer === 'undefined') return null
  const transfer = new DataTransfer()
  for (const path of paths) {
    try {
      transfer.items.add(new File([], baseName(path)))
    } catch {
      // A name the File constructor rejects only loses its placeholder entry.
    }
  }
  return transfer
}

function targetAt(x: number, y: number): Element {
  return document.elementFromPoint?.(x, y) || document.body || document.documentElement
}

function dispatch(type: string, target: EventTarget, x: number, y: number, transfer: DataTransfer | null) {
  const init: DragEventInit = {bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y}
  let event: Event
  try {
    event = new DragEvent(type, {...init, dataTransfer: transfer})
  } catch {
    // Engines without DragEvent (jsdom): a MouseEvent still carries the coordinates.
    event = new MouseEvent(type, init)
  }
  // jsdom and older engines ignore `dataTransfer` in the init dict.
  if (transfer && (event as DragEvent).dataTransfer !== transfer) {
    Object.defineProperty(event, 'dataTransfer', {value: transfer})
  }
  target.dispatchEvent(event)
}

export function createNativeFileDragReplayer() {
  let paths: string[] = []
  let current: Element | null = null

  const moveTo = (x: number, y: number) => {
    const next = targetAt(x, y)
    const transfer = fileTransfer(paths)
    if (next !== current) {
      if (current) dispatch('dragleave', current, x, y, transfer)
      dispatch('dragenter', next, x, y, transfer)
      current = next
    }
    dispatch('dragover', next, x, y, transfer)
  }

  return (drag: NativeFileDrag) => {
    switch (drag.type) {
      case 'enter':
        paths = [...drag.paths]
        current = null
        moveTo(drag.x, drag.y)
        break
      case 'over':
        moveTo(drag.x, drag.y)
        break
      case 'drop': {
        if (drag.paths.length) paths = [...drag.paths]
        const target = targetAt(drag.x, drag.y)
        pendingPaths = [...paths]
        try {
          dispatch('drop', target, drag.x, drag.y, fileTransfer(paths))
        } finally {
          // A drop nobody handled must not leak into the next one.
          pendingPaths = []
          paths = []
          current = null
        }
        break
      }
      case 'leave':
        // Outside the window: the page's leave checks look at the coordinates.
        dispatch('dragleave', current || document.documentElement, -1, -1, fileTransfer(paths))
        paths = []
        current = null
        break
    }
  }
}

/** Starts replaying native drops; returns the unsubscribe (no-op outside Tauri). */
export function installTauriFileDrop(): () => void {
  const shell = getTauriShellAPI()
  if (!shell) return () => {}
  const replay = createNativeFileDragReplayer()
  return shell.on('nativeFileDrag', (drag) => {
    if (drag && typeof drag === 'object' && 'type' in drag) replay(drag as NativeFileDrag)
  })
}
