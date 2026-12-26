import {describe, expect, it} from 'vitest'
import {parseComicInfo} from './comicInfo'

const parse = (body: string) => parseComicInfo(Buffer.from(`<?xml version="1.0"?><ComicInfo>${body}</ComicInfo>`))

describe('parseComicInfo', () => {
  it('reads the fields shown in the library', () => {
    expect(parse(`<Title>Part &amp; Whole</Title><Series>Тест</Series><Number>1.5</Number><Volume>2</Volume><Year>1999</Year>
      <Writer>A, B</Writer><Penciller>C</Penciller><Publisher>P</Publisher><Genre>G</Genre><LanguageISO>ru</LanguageISO>
      <Summary>S</Summary><Manga>YesAndRightToLeft</Manga>
      <Pages><Page Image="0"/><Page Image="3" Type="FrontCover"/></Pages>`)).toEqual({
      title: 'Part & Whole', series: 'Тест', number: '1.5', volume: '2', year: 1999, writer: 'A, B', artist: 'C',
      publisher: 'P', genre: 'G', language: 'ru', summary: 'S', direction: 'rtl', coverPage: 3,
    })
  })

  it('treats -1 as not set and reads left to right by default', () => {
    expect(parse('<Volume>-1</Volume><Year>-1</Year><Manga>Yes</Manga>'))
      .toMatchObject({volume: null, year: null, direction: 'ltr', coverPage: null, series: null})
  })

  it('ignores files that are not ComicInfo, are broken or declare entities', () => {
    expect(parseComicInfo(Buffer.from('<html/>'))).toBeNull()
    expect(parseComicInfo(Buffer.from('<ComicInfo><Title>'))).toBeNull()
    expect(parseComicInfo(Buffer.from('not xml'))).toBeNull()
    expect(parseComicInfo(Buffer.from('<!DOCTYPE x [<!ENTITY a "b">]><ComicInfo><Title>&a;</Title></ComicInfo>'))).toBeNull()
  })
})
