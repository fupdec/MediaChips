import {describe, expect, it} from 'vitest'
import {hammingDistanceWords, VisualHammingIndex, type HashWords} from './visualHammingIndex'

const words = (value: bigint): HashWords => [Number(value & 0xffffffffn), Number(value >> 32n)]

describe('exact 64-bit Hamming index', () => {
  it('counts unsigned bits across both 32-bit words', () => {
    expect(hammingDistanceWords([0, 0], [0xffffffff, 0xffffffff])).toBe(64)
    expect(hammingDistanceWords([0x80000000, 0], [0, 0x80000000])).toBe(2)
    expect(hammingDistanceWords([0xffffffff, 0x80000000], [0xffffffff, 0x80000000])).toBe(0)
  })

  it('matches exhaustive search at band boundaries and every supported radius', () => {
    let seed = 123456789
    const random = () => { seed ^= seed << 13; seed ^= seed >>> 17; seed ^= seed << 5; return seed >>> 0 }
    const data = Array.from({length: 80}, () => (BigInt(random()) << 32n) | BigInt(random()))
    for (let bit = 0; bit < 64; bit++) data.push((1n << BigInt(bit)) - 1n)
    for (let radius = 0; radius < 16; radius++) {
      const index = new VisualHammingIndex(radius)
      data.forEach((value, id) => index.add(id, words(value)))
      for (const query of data) {
        const expected = data.flatMap((value, id) => (value ^ query).toString(2).replace(/0/g, '').length <= radius ? [id] : [])
        expect(index.search(words(query)).sort((a, b) => a - b)).toEqual(expected)
      }
    }
  })
})
