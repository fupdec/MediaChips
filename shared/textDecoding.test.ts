import {describe, expect, it} from 'vitest'
import {decodeTextBytes} from './textDecoding'

const utf8 = (text: string) => new TextEncoder().encode(text)
/** Enough of windows-1251 for the tests: ASCII and А-я. */
const cp1251 = (text: string) => Uint8Array.from(text, (char) => {
  const code = char.charCodeAt(0)
  return code >= 0x410 && code <= 0x44f ? code - 0x410 + 0xc0 : code
})

describe('decodeTextBytes', () => {
  it('reads UTF-8 with and without BOM', () => {
    expect(decodeTextBytes(utf8('Привет'))).toBe('Привет')
    expect(decodeTextBytes(Uint8Array.from([0xef, 0xbb, 0xbf, ...utf8('Привет')]))).toBe('Привет')
    expect(decodeTextBytes(new Uint8Array())).toBe('')
  })

  it('reads UTF-16 with BOM in both byte orders', () => {
    expect(decodeTextBytes(Uint8Array.from([0xff, 0xfe, 0x48, 0, 0x3c, 4]))).toBe('Hм')
    expect(decodeTextBytes(Uint8Array.from([0xfe, 0xff, 0, 0x48, 4, 0x3c]))).toBe('Hм')
  })

  it('reads legacy Cyrillic and Western files', () => {
    expect(decodeTextBytes(cp1251('Привет мир'))).toBe('Привет мир')
    expect(decodeTextBytes(Uint8Array.from([0x43, 0x61, 0x66, 0xe9, 0x20, 0x61, 0x75, 0x20, 0x6c, 0x61, 0x69, 0x74])))
      .toBe('Café au lait')
  })

  it('keeps UTF-8 when the last character of a partial read is cut', () => {
    const cut = utf8('Привет').subarray(0, -1)
    expect(decodeTextBytes(cut, {partial: true})).toBe('Приве')
  })

  it('uses the charset declared by an HTML page that is mostly markup', () => {
    const page = '<html><head><meta charset="windows-1251"><title>Мир</title></head><body></body></html>'
    expect(decodeTextBytes(cp1251(page), {html: true})).toBe(page)
    const unknown = page.replace('windows-1251', 'no-such-charset')
    expect(() => decodeTextBytes(cp1251(unknown), {html: true})).not.toThrow()
  })
})
