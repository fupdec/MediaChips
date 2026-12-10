import {readFileSync} from 'node:fs'
import {join} from 'node:path'
import {ModuleKind, transpileModule} from 'typescript'
import {describe, expect, it} from 'vitest'
import {clusterVisualMatches, clusterVisualNearDuplicates, type VisualHashRow, type VisualSimilarityOptions} from './visualHashSimilarity'

// Frozen pre-index implementation: do not derive expected results from the optimized candidate path.
const source = readFileSync(join(process.cwd(), 'api/services/testFixtures/visualHashSimilarity.baseline.txt'), 'utf8')
const baseline = {} as typeof import('./visualHashSimilarity')
new Function('exports', transpileModule(source, {compilerOptions: {module: ModuleKind.CommonJS}}).outputText)(baseline)

function fixture(seed = 123456789, count = 45): VisualHashRow[] {
  const random = () => { seed ^= seed << 13; seed ^= seed >>> 17; seed ^= seed << 5; return seed >>> 0 }
  const hash = () => random().toString(16).padStart(8, '0') + random().toString(16).padStart(8, '0')
  const rows = Array.from({length: count}, (_, index) => ({
    id: index + 1, visualHash: hash(), visualHashThumbnail: hash(), visualHashTiles: Array.from({length: 9}, hash).join(':'),
  }))
  for (let i = 1; i < rows.length; i++) {
    if (i % 7 === 0) rows[i].visualHash = rows[i - 1].visualHash
    if (i % 5 === 0) rows[i].visualHashTiles = rows[i - 1].visualHashTiles
    if (i % 3 === 0) rows[i].visualHashThumbnail = rows[i - 2].visualHashThumbnail
    if (i % 4 === 0) rows[i].visualHashThumbnail = rows[i - 3].visualHashTiles.split(':')[3]
  }
  return rows.sort(() => (random() % 3) - 1)
}

function parity(rows: VisualHashRow[], options: VisualSimilarityOptions = {}) {
  expect(clusterVisualNearDuplicates(rows, options)).toEqual(baseline.clusterVisualNearDuplicates(rows, options))
  expect(clusterVisualMatches(rows, options)).toEqual(baseline.clusterVisualMatches(rows, options))
}

describe('indexed visual duplicate parity', () => {
  it('preserves complete groups, evidence, weak-pair order and transitive strong membership', () => {
    for (let seed = 1; seed <= 12; seed++) parity(fixture(seed))
  })

  it('preserves boundary/fractional thresholds and historical fallback semantics', {timeout: 20_000}, () => {
    const rows = fixture()
    for (const maxGridDistance of [0, 1, 10, 15, 16, 64, -1, NaN, Infinity]) {
      for (const maxTileDistance of [0, 8, 15, 16, 64, -1, NaN]) {
        parity(rows, {maxGridDistance, maxTileDistance})
      }
    }
    for (const minTileMatches of [-1, 0, .5, 1, 5.5, 6, 9, 10, Infinity, NaN]) {
      parity(rows, {minTileMatches, maxGridDistance: 3.5, maxTileDistance: 7.5})
    }
  })

  it('keeps malformed, partial, uppercase, thumbnail-only and duplicate-ID behaviour', () => {
    const rows = fixture(3, 20)
    for (const hash of ['', 'bad input', 'ff', '1'.repeat(17), ' FFFFFFFFFFFFFFFF ']) {
      rows.push({id: rows.length + 1, visualHash: hash, visualHashThumbnail: 'FFFFFFFFFFFFFFFF', visualHashTiles: 'ff:bad:FFFFFFFFFFFFFFFF::12345678901234567'})
    }
    rows.push({...rows[0]}, {...rows[1], id: -1}, {...rows[2], id: Infinity})
    parity(rows)
    parity(rows, {minTileMatches: 0})
  })

  it('preserves dense evidence and does not bridge strong groups through shared covers', () => {
    const rows = Array.from({length: 40}, (_, i) => ({id: i + 1,
      visualHash: i < 20 ? 'ffffffffffffffff' : '0000000000000000',
      visualHashThumbnail: 'aaaaaaaaaaaaaaaa',
      visualHashTiles: Array(9).fill(i < 20 ? 'ffffffffffffffff' : '0000000000000000').join(':'),
    }))
    parity(rows)
  })

  it('keeps exact grid/tile boundaries, first matching frame and both thumbnail directions', () => {
    const rows: VisualHashRow[] = []
    const hash = 'aaaaaaaaaaaaaaaa'
    for (const bits of [0, 1, 7, 8, 9, 10, 11, 15, 16]) {
      const near = (BigInt('0x' + hash) ^ ((1n << BigInt(bits)) - 1n)).toString(16).padStart(16, '0')
      rows.push({id: rows.length + 1, visualHash: near, visualHashThumbnail: near,
        visualHashTiles: Array(9).fill(near).join(':')})
    }
    rows.push({id: 30, visualHash: '0000000000000000', visualHashTiles: Array(9).fill(hash).join(':')})
    rows.push({id: 31, visualHash: '', visualHashThumbnail: hash})
    for (const maxTileDistance of [0, 7, 8, 9, 15, 16]) {
      parity(rows, {maxGridDistance: 0, maxTileDistance, minTileMatches: 6})
      parity([...rows].reverse(), {maxGridDistance: 10, maxTileDistance, minTileMatches: 5.5})
    }
  })
})
