import {describe, expect, it} from 'vitest'
import {
  MAX_WHATS_NEW_HIGHLIGHTS,
  highlightSeenKey,
  pickHomeHighlights,
  pickWhatsNewHighlights,
  WHATS_NEW_HIGHLIGHTS,
  type WhatsNewHighlight,
} from './whatsNewHighlights'

const card = (id: string, sinceVersion: string, priority: number, extra: Partial<WhatsNewHighlight> = {}): WhatsNewHighlight => ({
  id,
  changelogTitle: `title ${id}`,
  sinceVersion,
  priority,
  icon: 'star',
  titleKey: `t.${id}`,
  bodyKey: `b.${id}`,
  actionKey: `a.${id}`,
  action: {kind: 'route', to: '/media'},
  ...extra,
})

const base = {isSfw: false, trialDaysLeft: null as number | null}
const ids = (list: WhatsNewHighlight[]) => list.map((item) => item.id)

describe('pickWhatsNewHighlights', () => {
  const all = [card('a', '2.1.0', 2), card('b', '2.2.0', 1), card('c', '2.3.0', 3)]

  it('keeps cards introduced after the last seen version up to the current one', () => {
    const picked = pickWhatsNewHighlights({...base, highlights: all, lastSeenVersion: '2.0.0', currentVersion: '2.2.0'})
    expect(ids(picked)).toEqual(['b', 'a'])
  })

  it('skips features the user already saw and features of later releases', () => {
    const picked = pickWhatsNewHighlights({...base, highlights: all, lastSeenVersion: 'v2.1.0', currentVersion: 'v2.2.0'})
    expect(ids(picked)).toEqual(['b'])
  })

  it('returns nothing without versions or when nothing is new', () => {
    expect(pickWhatsNewHighlights({...base, highlights: all, lastSeenVersion: '', currentVersion: '2.2.0'})).toEqual([])
    expect(pickWhatsNewHighlights({...base, highlights: all, lastSeenVersion: '2.3.0', currentVersion: '2.3.0'})).toEqual([])
  })

  it('hides SFW-excluded cards in store builds', () => {
    const list = [card('adult', '2.2.0', 1, {hideInSfw: true}), card('plain', '2.2.0', 2)]
    const input = {highlights: list, lastSeenVersion: '2.1.0', currentVersion: '2.2.0', trialDaysLeft: null}
    expect(ids(pickWhatsNewHighlights({...input, isSfw: true}))).toEqual(['plain'])
    expect(ids(pickWhatsNewHighlights({...input, isSfw: false}))).toEqual(['adult', 'plain'])
  })

  it('shows trial cards only while a trial is running', () => {
    const list = [card('pro', '2.2.0', 1, {requiresTrial: true})]
    const input = {...base, highlights: list, lastSeenVersion: '2.1.0', currentVersion: '2.2.0'}
    expect(pickWhatsNewHighlights({...input, trialDaysLeft: null})).toEqual([])
    expect(pickWhatsNewHighlights({...input, trialDaysLeft: 0})).toEqual([])
    expect(ids(pickWhatsNewHighlights({...input, trialDaysLeft: 12}))).toEqual(['pro'])
  })

  it('caps the list by priority', () => {
    const many = [1, 2, 3, 4, 5].map((n) => card(`c${n}`, '2.2.0', 10 - n))
    const picked = pickWhatsNewHighlights({...base, highlights: many, lastSeenVersion: '2.1.0', currentVersion: '2.2.0'})
    expect(ids(picked)).toEqual(['c5', 'c4', 'c3'])
    expect(picked).toHaveLength(MAX_WHATS_NEW_HIGHLIGHTS)
  })
})

describe('pickHomeHighlights', () => {
  const list = [card('a', '2.2.0', 2), card('b', '2.2.1', 1), card('c', '2.1.0', 3), card('d', '2.3.0', 4)]
  const input = {...base, seenHintIds: [] as string[], highlights: list, currentVersion: '2.2.1'}

  it('shows cards of the running minor release, best first', () => {
    expect(ids(pickHomeHighlights(input))).toEqual(['b', 'a'])
  })

  it('hides cards of other minor releases and of newer versions', () => {
    expect(ids(pickHomeHighlights({...input, currentVersion: '2.2.0'}))).toEqual(['a'])
    expect(pickHomeHighlights({...input, currentVersion: ''})).toEqual([])
  })

  it('drops cards that were used or closed', () => {
    expect(ids(pickHomeHighlights({...input, seenHintIds: [highlightSeenKey('b')]}))).toEqual(['a'])
  })

  it('applies the SFW and trial rules', () => {
    const rules = [card('x', '2.2.0', 1, {hideInSfw: true}), card('y', '2.2.0', 2, {requiresTrial: true})]
    const args = {...input, highlights: rules}
    expect(pickHomeHighlights({...args, isSfw: true, trialDaysLeft: 5}).map((i) => i.id)).toEqual(['y'])
    expect(pickHomeHighlights({...args, trialDaysLeft: null}).map((i) => i.id)).toEqual(['x'])
  })
})

describe('WHATS_NEW_HIGHLIGHTS', () => {
  it('has unique ids', () => {
    const list = WHATS_NEW_HIGHLIGHTS.map((item) => item.id)
    expect(new Set(list).size).toBe(list.length)
  })
})
