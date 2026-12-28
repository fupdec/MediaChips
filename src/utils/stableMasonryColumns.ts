import {isRemovalOrAppend} from '@/utils/listContinuity'
import {packMasonryColumns, type MasonryColumn} from '@/utils/gridLayout'

/**
 * Masonry packing that keeps cards in their column when others are removed. A full repack moves
 * most cards to another column, and Vue has to remount every moved card, so the grid flickers.
 */
export function createStableMasonryPacker<T extends {id: number | string}>() {
  let previousIds: Array<number | string> = []
  let previousColumns = new Map<number | string, number>()
  let previousLayout = ''

  return (
    items: T[],
    columnCount: number,
    getItemHeight: (item: T, colWidth: number) => number,
    colWidth: number,
    gapY = 0,
  ): MasonryColumn<T>[] => {
    const count = Math.max(1, columnCount)
    const ids = items.map(item => item.id)
    const layout = `${count}:${colWidth}:${gapY}`
    const keepColumns = layout === previousLayout && isRemovalOrAppend(previousIds, ids)

    const columns = keepColumns
      ? packAroundKept(items, count, item => getItemHeight(item, colWidth), gapY, previousColumns)
      : packMasonryColumns(items, count, getItemHeight, colWidth, gapY)

    previousIds = ids
    previousLayout = layout
    previousColumns = new Map(columns.flatMap((column, index) =>
      column.items.map(({item}) => [item.id, index] as const)))
    return columns
  }
}

function packAroundKept<T extends {id: number | string}>(
  items: T[],
  count: number,
  getHeight: (item: T) => number,
  gapY: number,
  keptColumns: ReadonlyMap<number | string, number>,
): MasonryColumn<T>[] {
  const columns: MasonryColumn<T>[] = Array.from({length: count}, () => ({items: []}))
  const heights = new Array<number>(count).fill(0)
  const shortest = () => heights.indexOf(Math.min(...heights))

  items.forEach((item, index) => {
    const column = keptColumns.get(item.id) ?? shortest()
    columns[column].items.push({item, index})
    heights[column] += getHeight(item) + gapY
  })

  // Many removals from one column leave it short: move only trailing cards, and only while that evens it out.
  for (let moves = 0; moves < items.length; moves += 1) {
    const from = heights.indexOf(Math.max(...heights))
    const to = shortest()
    const last = columns[from].items.at(-1)
    if (!last) break
    const height = getHeight(last.item) + gapY
    if (heights[from] - heights[to] <= height) break
    columns[from].items.pop()
    columns[to].items.push(last)
    heights[from] -= height
    heights[to] += height
  }
  return columns
}
