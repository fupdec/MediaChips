/** Digit runs compare by magnitude without converting long file numbers to floats. */
export function naturalSortKey(value: unknown): string | null {
  return value == null ? null : String(value).toLowerCase().replace(/\d+/g, (digits) => {
    const number = digits.replace(/^0+(?=\d)/, '')
    return `\u0001${String(number.length).padStart(10, '0')}${number}\u0001`
  })
}

