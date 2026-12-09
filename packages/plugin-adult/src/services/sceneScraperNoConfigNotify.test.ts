import {beforeEach, describe, expect, it, vi} from 'vitest'

const setNotification = vi.fn(() => 42)
const routerPush = vi.fn()

vi.mock('@/services/notificationService', () => ({
  setNotification: (...args: unknown[]) => setNotification(...args),
}))

vi.mock('@/router', () => ({
  default: {push: (...args: unknown[]) => routerPush(...args)},
}))

vi.mock('@/composable/metaCatalog', () => ({
  reloadMetaCatalog: vi.fn(),
}))

vi.mock('@/stores/settings', () => ({
  useSettingsStore: () => ({tpdbApiKey: ''}),
}))

vi.mock('./ensureSceneScraperMeta', () => ({
  ensureSceneScraperMeta: vi.fn(),
}))

import {
  notifySceneScraperNoConfig,
  openSceneScraperSettings,
  sceneScraperSettingsQuery,
} from './sceneScraperNoConfigNotify'

describe('sceneScraperNoConfigNotify', () => {
  beforeEach(() => {
    setNotification.mockClear()
    routerPush.mockClear()
  })

  it('builds settings query with optional media type', () => {
    expect(sceneScraperSettingsQuery(null)).toEqual({
      tab: 'plugins',
      section: 'adult_scraper',
    })
    expect(sceneScraperSettingsQuery(7)).toEqual({
      tab: 'plugins',
      section: 'adult_scraper',
      mediaTypeId: '7',
    })
  })

  it('opens scraper settings deep-link', () => {
    openSceneScraperSettings(12)
    expect(routerPush).toHaveBeenCalledWith({
      path: '/settings',
      query: {
        tab: 'plugins',
        section: 'adult_scraper',
        mediaTypeId: '12',
      },
    })
  })

  it('notifies with quick setup and settings actions', () => {
    const t = (key: string) => key
    notifySceneScraperNoConfig({mediaTypeId: 3, t})

    expect(setNotification).toHaveBeenCalledTimes(1)
    const payload = setNotification.mock.calls[0][0]
    expect(payload.type).toBe('warning')
    expect(payload.title).toBe('scene_scraper.auto_scrape_failed')
    expect(payload.text).toBe('scene_scraper.auto_scrape_error.no_config')
    expect(payload.timeout).toBe(12000)
    expect(payload.actions.map((action: {id?: string}) => action.id)).toEqual([
      'scene-scraper-quick-setup',
      'scene-scraper-open-settings',
    ])

    payload.actions[1].action()
    expect(routerPush).toHaveBeenCalledWith({
      path: '/settings',
      query: {
        tab: 'plugins',
        section: 'adult_scraper',
        mediaTypeId: '3',
      },
    })
  })

  it('skips quick setup when media type is missing', () => {
    const t = (key: string) => key
    notifySceneScraperNoConfig({t})

    const payload = setNotification.mock.calls[0][0]
    expect(payload.actions.map((action: {id?: string}) => action.id)).toEqual([
      'scene-scraper-open-settings',
    ])
  })
})
