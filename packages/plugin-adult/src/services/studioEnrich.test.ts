import {describe, expect, it} from 'vitest'
import {pickStudioSiteImages} from './studioEnrich'

describe('pickStudioSiteImages', () => {
  it('prefers poster for the card and logo for the header', () => {
    expect(pickStudioSiteImages({
      logo: 'https://cdn.example/logo.png',
      poster: 'https://cdn.example/poster.jpg',
      favicon: 'https://cdn.example/favicon.png',
    })).toEqual({
      main: 'https://cdn.example/poster.jpg',
      header: 'https://cdn.example/logo.png',
    })
  })

  it('falls back to favicon then logo when there is no poster', () => {
    expect(pickStudioSiteImages({
      logo: 'https://cdn.example/logo.png',
      favicon: 'https://cdn.example/favicon.png',
    })).toEqual({
      main: 'https://cdn.example/favicon.png',
      header: 'https://cdn.example/logo.png',
    })
  })

  it('uses the same image for both slots when only a logo exists', () => {
    expect(pickStudioSiteImages({
      logo: 'https://cdn.example/logo.png',
    })).toEqual({
      main: 'https://cdn.example/logo.png',
      header: 'https://cdn.example/logo.png',
    })
  })

  it('ignores blank strings', () => {
    expect(pickStudioSiteImages({
      logo: '  ',
      poster: '',
      favicon: 'https://cdn.example/favicon.png',
    })).toEqual({
      main: 'https://cdn.example/favicon.png',
      header: 'https://cdn.example/favicon.png',
    })
  })
})
