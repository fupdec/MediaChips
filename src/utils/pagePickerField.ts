/** From this many options a flat dropdown gets unwieldy: show a searchable grid panel instead. */
export const PICKER_PANEL_THRESHOLD = 10

export type PickerOption = {
  kind: 'option'
  value: string
  title: string
  icon?: string
}

export type PickerHeader = {kind: 'header'; value: string; title: string}
export type PickerDivider = {kind: 'divider'; value: string; title: string}

export type PickerEntry = PickerOption | PickerHeader | PickerDivider

export const pickerOption = (value: string, title: string, icon?: string): PickerOption =>
  ({kind: 'option', value, title, icon})

/** Splits `text` into plain / matching parts for a case-insensitive `query`. */
export function highlightPickerMatch(text: string, query: string): Array<{text: string; match: boolean}> {
  const needle = String(query || '').trim().toLowerCase()
  if (!needle || !text) return [{text, match: false}]

  const lower = text.toLowerCase()
  const parts: Array<{text: string; match: boolean}> = []
  let cursor = 0

  while (cursor < text.length) {
    const index = lower.indexOf(needle, cursor)
    if (index < 0) {
      parts.push({text: text.slice(cursor), match: false})
      break
    }
    if (index > cursor) parts.push({text: text.slice(cursor, index), match: false})
    parts.push({text: text.slice(index, index + needle.length), match: true})
    cursor = index + needle.length
  }

  return parts.length ? parts : [{text, match: false}]
}
