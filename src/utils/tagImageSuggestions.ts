import {GRID_SPRITE} from '@/utils/gridSprite'

/** How many CLIP matches the "suggest from library" dialog shows. */
export const TAG_SUGGESTION_LIMIT = 24

export interface SuggestionRect {
  x: number
  y: number
  width: number
  height: number
}

/** The tag name is the CLIP query; synonyms are only a fallback for a nameless tag. */
export function buildSuggestionQuery(name?: string | null, synonyms?: string | null): string {
  const main = String(name || '').trim()
  if (main) return main
  return String(synonyms || '').split(',').map((entry) => entry.trim()).find(Boolean) || ''
}

/** Pixel box of one tile inside a 3×3 contact sheet; null when the index is not a tile. */
export function gridTileRect(
  sheetWidth: number,
  sheetHeight: number,
  tileIndex: number | null | undefined,
  cols: number = GRID_SPRITE.cols,
  rows: number = GRID_SPRITE.rows,
): SuggestionRect | null {
  if (tileIndex == null) return null
  const index = Number(tileIndex)
  if (!Number.isInteger(index) || index < 0 || index >= cols * rows) return null
  if (!(sheetWidth > 0) || !(sheetHeight > 0)) return null
  const width = Math.floor(sheetWidth / cols)
  const height = Math.floor(sheetHeight / rows)
  if (width < 1 || height < 1) return null
  return {x: (index % cols) * width, y: Math.floor(index / cols) * height, width, height}
}
