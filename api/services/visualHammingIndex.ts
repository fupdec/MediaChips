export type HashWords = readonly [number, number]

function popcount32(value: number): number {
  value -= (value >>> 1) & 0x55555555
  value = (value & 0x33333333) + ((value >>> 2) & 0x33333333)
  return Math.imul((value + (value >>> 4)) & 0x0f0f0f0f, 0x01010101) >>> 24
}

export function hammingDistanceWords(a: HashWords, b: HashWords): number {
  return popcount32(a[0] ^ b[0]) + popcount32(a[1] ^ b[1])
}

function bandValue(words: HashWords, start: number, width: number): number {
  const value = start >= 32 ? words[1] >>> (start - 32)
    : start + width <= 32 ? words[0] >>> start
      : (words[0] >>> start) | (words[1] << (32 - start))
  return width === 32 ? value >>> 0 : value & (2 ** width - 1)
}

/** Exact radius search: at most r changed bits leave one of r+1 disjoint bands intact. */
export class VisualHammingIndex {
  private readonly bands: Array<{start: number; width: number; buckets: Map<number, number[]>}>
  private readonly words = new Map<number, HashWords>()

  constructor(private readonly radius: number) {
    if (!Number.isInteger(radius) || radius < 0 || radius >= 16) throw new Error('Unsupported Hamming index radius')
    // Two bands also keep the zero-radius case within exact 32-bit integer arithmetic.
    const count = Math.max(2, radius + 1)
    this.bands = Array.from({length: count}, (_, i) => {
      const start = Math.floor(i * 64 / count)
      return {start, width: Math.floor((i + 1) * 64 / count) - start, buckets: new Map()}
    })
  }

  add(id: number, words: HashWords): void {
    this.words.set(id, words)
    for (const {start, width, buckets} of this.bands) {
      const key = bandValue(words, start, width)
      const bucket = buckets.get(key)
      if (bucket) bucket.push(id)
      else buckets.set(key, [id])
    }
  }

  search(words: HashWords): number[] {
    const seen = new Set<number>()
    const matches: number[] = []
    for (const {start, width, buckets} of this.bands) {
      for (const id of buckets.get(bandValue(words, start, width)) ?? []) {
        if (seen.has(id)) continue
        seen.add(id)
        if (hammingDistanceWords(words, this.words.get(id)!) <= this.radius) matches.push(id)
      }
    }
    return matches
  }
}
