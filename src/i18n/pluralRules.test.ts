import {describe, expect, it} from 'vitest'
import {createI18n} from 'vue-i18n'
import en from './en'
import ru from './ru'
import {pluralRules} from './pluralRules'

function translator(locale: string, messages: Record<string, unknown>) {
  const i18n = createI18n({legacy: false, locale, pluralRules, messages: {[locale]: messages} as never})
  const t = i18n.global.t as unknown as (key: string, named: Record<string, unknown>, plural: number) => string
  return (key: string, count: number) => t(key, {count}, count)
}

describe('pluralRules', () => {
  it.each([
    [0, '0 файлов'], [1, '1 файл'], [2, '2 файла'], [5, '5 файлов'], [11, '11 файлов'],
    [12, '12 файлов'], [21, '21 файл'], [42, '42 файла'], [111, '111 файлов'], [1002, '1002 файла'],
  ])('ru: folder file count %i', (count, text) => {
    expect(translator('ru', ru)('folders_browser.media_count', count)).toBe(text)
  })

  it.each([[1, '1 изображение'], [2, '2 изображения'], [5, '5 изображений']])('ru: gallery image count %i', (count, text) => {
    expect(translator('ru', ru)('galleries.image_count', count)).toBe(text)
  })

  it.each([[1, 'a'], [2, 'b'], [5, 'c'], [21, 'c'], [22, 'b'], [112, 'c']])('pl: %i', (count, text) => {
    expect(translator('pl', {k: 'a | b | c'})('k', count)).toBe(text)
  })

  it('keeps the usual rule for two forms', () => {
    const pl = translator('pl', {k: 'one | other'})
    expect([pl('k', 1), pl('k', 2), pl('k', 5)]).toEqual(['one', 'other', 'other'])
    const enCount = translator('en', en)
    expect([enCount('folders_browser.media_count', 1), enCount('folders_browser.media_count', 42)]).toEqual(['1 file', '42 files'])
  })
})
