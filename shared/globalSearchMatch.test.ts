import {describe, expect, it} from 'vitest'
import {
  matchesGlobalSearchName,
  createGlobalSearchMatcher,
  splitGlobalSearchTokens,
  tokenMatchesQueryPart,
} from './globalSearchMatch'

describe('globalSearchMatch', () => {
  it('splits CamelCase and matches LIKE substrings', () => {
    expect(splitGlobalSearchTokens('JulesJordan')).toEqual(
      expect.arrayContaining(['julesjordan', 'jules', 'jordan']),
    )
    expect(tokenMatchesQueryPart('action', 'act')).toBe(true)
    expect(tokenMatchesQueryPart('analise', 'anal')).toBe(true)
    expect(matchesGlobalSearchName('JulesJordan', 'jordan')).toBe(true)
    expect(matchesGlobalSearchName('Lana Analise', 'anal')).toBe(true)
  })

  it('keeps progressive prefixes for longer words', () => {
    for (const part of ['m', 'mo', 'mou', 'moun', 'mount', 'mounta', 'mountai', 'mountain']) {
      expect(tokenMatchesQueryPart('mountain', part)).toBe(true)
      expect(matchesGlobalSearchName('Mountain Peak', part)).toBe(true)
    }
  })

  it.each([
    ['JulesJordan', 'jules jordan', true],
    ['Mountain Peak', '  PEAK mountain  ', true],
    ['Mountain Peak', 'mountain missing', false],
    ['Отпуск в горах', 'ГОРАХ отпуск', true],
    ['北京故事', '北京', true],
    ['İstanbul', 'i\u0307st', true],
    ['ΟΣAlpha', 'ος alpha', true],
    ['ΟΣAlpha', 'οσalpha', true],
    ['ΟΣAlpha', 'ος missing', false],
    ['Photo_2026-12.jpg', '2026 jpg', true],
    ['Photo_2026-12.jpg', '_2026-', true],
    [null, 'photo', false],
    [undefined, 'photo', false],
    ['', 'photo', false],
    ['Photo', '  ', false],
  ] as const)('matches %s against %s without changing substring or Unicode semantics', (name, query, expected) => {
    expect(matchesGlobalSearchName(name, query)).toBe(expected)
    expect(createGlobalSearchMatcher(query)(name)).toBe(expected)
  })

  it('reuses one query across names without retaining previous match state', () => {
    const matches = createGlobalSearchMatcher('  MOUNTAIN peak ')
    expect(['Mountain Peak', 'Mountain', null, 'Peak Mountain', ''].map(matches)).toEqual([
      true, false, false, true, false,
    ])
  })

  it('agrees with token-based matching across mixed scripts and query parts', () => {
    const names = ['JulesJordan', 'XMLParser2026', 'ΟΣAlpha', 'İstanbul', 'Отпуск', '北京故事', 'Photo_12.jpg']
    const queries = ['jules jordan', 'xml parser', 'ος alpha', 'i\u0307st', 'ОТП', '北京', '12 jpg', 'missing', '']
    for (const rawQuery of queries) {
      const parts = rawQuery.trim().toLowerCase().split(/\s+/).filter(Boolean)
      const matches = createGlobalSearchMatcher(rawQuery)
      for (const name of names) {
        const tokens = splitGlobalSearchTokens(name)
        const expected = parts.length > 0 && parts.every(part => (
          name.toLowerCase().includes(part) || tokens.some(token => token.includes(part))
        ))
        expect(matches(name)).toBe(expected)
      }
    }
  })
})
