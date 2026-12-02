import {describe, expect, it} from 'vitest'
import {
  isLayoutCorrectionEnabled,
  keyboardLayoutAlternatives,
  matchWithLayoutFallback,
  switchKeyboardLayout,
  transliterateCyrillic,
} from './keyboardLayoutQuery'

describe('keyboardLayoutQuery', () => {
  it('retypes Russian-layout text as English and back', () => {
    expect(switchKeyboardLayout('ыац')).toBe('sfw')
    expect(switchKeyboardLayout('ЫАЦ')).toBe('SFW')
    expect(switchKeyboardLayout('yfcnhjqrb')).toBe('настройки')
    expect(switchKeyboardLayout('ыуеештпы 2')).toBe('settings 2')
  })

  it('leaves mixed-script text untouched in the simple switch', () => {
    expect(switchKeyboardLayout('sfw фильтр')).toBe('sfw фильтр')
    expect(switchKeyboardLayout('123')).toBe('123')
  })

  it('transliterates Cyrillic with the primary spelling first', () => {
    const variants = transliterateCyrillic('сфв')
    expect(variants[0]).toBe('sfv')
    expect(variants).toContain('sfw')
    expect(transliterateCyrillic('sfw')).toEqual([])
    expect(transliterateCyrillic('щука щука щука').length).toBeLessThanOrEqual(8)
  })

  it('lists alternatives without the original and duplicates', () => {
    expect(keyboardLayoutAlternatives('ыац')[0]).toBe('sfw')
    expect(keyboardLayoutAlternatives('сфв')).toContain('sfw')
    expect(keyboardLayoutAlternatives('  ')).toEqual([])
    expect(keyboardLayoutAlternatives('sfw')).not.toContain('sfw')
    expect(keyboardLayoutAlternatives('sfw', 'ru')[0]).toBe('ыац')
  })

  it('handles the Ukrainian keys and mixed input', () => {
    expect(keyboardLayoutAlternatives('іац')).toContain('sfw')
    expect(keyboardLayoutAlternatives('sfw ашдеук')).toContain('sfw filter')
  })

  it('converts Korean 2-set input in both directions', () => {
    expect(keyboardLayoutAlternatives('ㄴㄹㅈ')).toContain('sfw')
    expect(keyboardLayoutAlternatives('설정')).toContain('tjfwjd')
    expect(keyboardLayoutAlternatives('tjfwjd', 'ko')[0]).toBe('설정')
    expect(keyboardLayoutAlternatives('rhkswkdtl', 'ko')[0]).toBe('관장시')
    expect(keyboardLayoutAlternatives('dkssud', 'ko')[0]).toBe('안녕')
  })

  it('converts Japanese romaji input in both directions', () => {
    expect(keyboardLayoutAlternatives('せっちんgs')).toContain('settings')
    expect(keyboardLayoutAlternatives('ｓｆｗ')[0]).toBe('sfw')
    const fromRomaji = keyboardLayoutAlternatives('firuta-', 'ja')
    expect(fromRomaji[0]).toBe('フィルター')
    expect(fromRomaji).toContain('ふぃるたー')
    expect(keyboardLayoutAlternatives('kyasshu', 'ja')).toContain('キャッシュ')
    expect(keyboardLayoutAlternatives('シャ')).toContain('sha')
  })

  it('converts Zhuyin symbols back to keys', () => {
    expect(keyboardLayoutAlternatives('ㄋㄑㄊ')).toContain('sfw')
  })

  it('converts Latin layouts of the UI locale first', () => {
    expect(keyboardLayoutAlternatives('zoom', 'de')[0]).toBe('yoom')
    expect(keyboardLayoutAlternatives('sfz', 'fr')).toContain('sfw')
    expect(keyboardLayoutAlternatives('qfficher', 'fr')[0]).toBe('afficher')
    expect(keyboardLayoutAlternatives('settıngs', 'tr')).toContain('settings')
    expect(keyboardLayoutAlternatives('espa;ol', 'es')[0]).toBe('español')
    expect(keyboardLayoutAlternatives('gr;n', 'de')[0]).toBe('grön')
  })

  it('uses alternatives only when the original finds nothing', () => {
    const items = ['SFW mode', 'Настройки', 'フィルター']
    const match = (q: string) => items.filter((item) => item.toLowerCase().includes(q.toLowerCase()))

    expect(matchWithLayoutFallback('sfw', match)).toEqual({query: 'sfw', results: ['SFW mode'], corrected: false})
    expect(matchWithLayoutFallback('ыац', match)).toEqual({query: 'sfw', results: ['SFW mode'], corrected: true})
    expect(matchWithLayoutFallback('сфв', match)).toEqual({query: 'sfw', results: ['SFW mode'], corrected: true})
    expect(matchWithLayoutFallback('yfcnh', match)).toEqual({query: 'настр', results: ['Настройки'], corrected: true})
    expect(matchWithLayoutFallback('firuta', match, {locale: 'ja'})).toEqual({query: 'フィルタ', results: ['フィルター'], corrected: true})
    expect(matchWithLayoutFallback('zzz', match)).toEqual({query: 'zzz', results: [], corrected: false})
  })

  it('does nothing when the option is off', () => {
    const match = (q: string) => (q === 'sfw' ? ['SFW mode'] : [])
    expect(matchWithLayoutFallback('ыац', match, {enabled: false})).toEqual({query: 'ыац', results: [], corrected: false})
    expect(isLayoutCorrectionEnabled('0')).toBe(false)
    expect(isLayoutCorrectionEnabled('1')).toBe(true)
    expect(isLayoutCorrectionEnabled(undefined)).toBe(true)
  })
})
