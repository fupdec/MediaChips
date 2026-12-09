import {beforeEach, describe, expect, it, vi} from 'vitest'

const setNotification = vi.fn(() => 42)

vi.mock('@/services/notificationService', () => ({
  setNotification: (...args: unknown[]) => setNotification(...args),
}))

vi.mock('@/composable/metaCatalog', () => ({
  reloadMetaCatalog: vi.fn(),
}))

vi.mock('@/stores/settings', () => ({
  useSettingsStore: () => ({tpdbApiKey: 'x'}),
}))

vi.mock('./ensurePerformerScraperMeta', () => ({
  ensurePerformerScraperMeta: vi.fn(),
}))

vi.mock('./sceneScraperNoConfigNotify', () => ({
  openSceneScraperSettings: vi.fn(),
}))

import {
  buildPerformerScrapeFailureText,
  notifyPerformerAutoScrapeFailure,
  performerScrapeErrorMessage,
} from './performerScraperNotify'

describe('performerScraperNotify', () => {
  const t = (key: string) => key

  beforeEach(() => {
    setNotification.mockClear()
  })

  it('maps known error codes to i18n keys', () => {
    expect(performerScrapeErrorMessage('not_found', t)).toBe('scraper.auto_scrape_error.not_found')
    expect(performerScrapeErrorMessage('no_scraper_fields', t)).toBe(
      'scraper.auto_scrape_error.no_scraper_fields',
    )
    expect(performerScrapeErrorMessage('weird', t)).toBe('scraper.auto_scrape_error.unknown_error')
  })

  it('puts tag name and reason on separate lines', () => {
    expect(buildPerformerScrapeFailureText({
      tagName: 'Larissa Leite',
      error: 'not_found',
      t,
    })).toBe('Larissa Leite\nscraper.auto_scrape_error.not_found')
  })

  it('appends server detail for api failures', () => {
    expect(buildPerformerScrapeFailureText({
      tagName: 'Ada',
      error: 'api_error',
      errorDetail: 'Request failed with status code 500',
      t,
    })).toBe(
      'Ada\nscraper.auto_scrape_error.api_error\nRequest failed with status code 500',
    )
  })

  it('offers quick setup and settings for missing field mapping', () => {
    notifyPerformerAutoScrapeFailure({
      result: {tagName: 'Ada', error: 'no_scraper_fields'},
      meta: {id: 9} as never,
      t,
    })

    const payload = setNotification.mock.calls[0][0]
    expect(payload.type).toBe('error')
    expect(payload.text).toContain('Ada')
    expect(payload.text).toContain('scraper.auto_scrape_error.no_scraper_fields')
    expect(payload.actions.map((action: {id?: string}) => action.id)).toEqual([
      'performer-scraper-quick-setup',
      'performer-scraper-open-settings',
    ])
  })

  it('offers settings for missing API key', () => {
    notifyPerformerAutoScrapeFailure({
      result: {tagName: 'Ada', error: 'no_api_key'},
      t,
    })

    const payload = setNotification.mock.calls[0][0]
    expect(payload.actions.map((action: {id?: string}) => action.id)).toEqual([
      'performer-scraper-open-settings',
    ])
  })

  it('skips actions for a plain not-found miss', () => {
    notifyPerformerAutoScrapeFailure({
      result: {tagName: 'Ada', error: 'not_found'},
      t,
    })

    const payload = setNotification.mock.calls[0][0]
    expect(payload.type).toBe('warning')
    expect(payload.actions).toEqual([])
  })
})
