export type DialogHeaderButtonKind = 'primary' | 'tonal' | 'quiet'
export type DialogHeaderTone = 'primary' | 'error' | 'warning' | 'success' | 'info'

export interface DialogHeaderButton {
  /** Visual weight. Auto when omitted: see kindOf(). */
  kind?: DialogHeaderButtonKind
  /** Hint badge. 'mod+s' also makes the header run this button on Ctrl/⌘+S. */
  shortcut?: string
  icon?: string
  text?: string
  title?: string
  color?: string
  outlined?: boolean
  disabled?: boolean
  loading?: boolean
  order?: number
  /** Consecutive buttons with the same group are joined into one segmented control. */
  group?: string
  action?: () => void
  function?: () => void
}
