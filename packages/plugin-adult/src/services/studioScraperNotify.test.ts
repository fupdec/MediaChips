import {beforeEach, describe, expect, it, vi} from 'vitest'

const setNotification = vi.fn(() => 7)

vi.mock('@/services/notificationService', () => ({
  setNotification: (...args: unknown[]) => setNotification(...args),
}))

vi.mock('./sceneScraperNoConfigNotify', () => ({
  openSceneScraperSettings: vi.fn(),
}))

import {
  buildStudioScrapeFailureText,
  notifyStudioAutoScrapeFailure,
  studioScrapeErrorMessage,
} from './studioScraperNotify'

describe('studioScraperNotify', () => {
  const t = (key: string) => key

  beforeEach(() => {
    setNotification.mockClear()
  })

  it('maps known error codes to i18n keys', () => {
    expect(studioScrapeErrorMessage('not_found', t)).toBe('scraper.studio_auto_scrape_error.not_found')
    expect(studioScrapeErrorMessage('api_error', t)).toBe('scraper.studio_auto_scrape_error.api_error')
    expect(studioScrapeErrorMessage('weird', t)).toBe('scraper.studio_auto_scrape_error.unknown_error')
  })

  it('appends the concrete server detail under the i18n reason', () => {
    expect(buildStudioScrapeFailureText({
      tagName: 'Jules Jordan',
      error: 'api_error',
      errorDetail: 'Cannot GET /api/scraper/sites',
      t,
    })).toBe(
      'Jules Jordan\nscraper.studio_auto_scrape_error.api_error\nCannot GET /api/scraper/sites',
    )
  })

  it('offers settings for a missing API key', () => {
    notifyStudioAutoScrapeFailure({
      result: {tagName: 'Jules Jordan', error: 'no_api_key'},
      t,
    })

    const payload = setNotification.mock.calls[0][0]
    expect(payload.actions.map((action: {id?: string}) => action.id)).toEqual([
      'studio-scraper-open-settings',
    ])
  })
})
