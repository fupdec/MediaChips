/** Right-click on a card outside the current selection acts on that card alone. */
export function contextMenuRetargetsSelection(isSelect: boolean, targetSelected: boolean): boolean {
  return isSelect && !targetSelected
}
