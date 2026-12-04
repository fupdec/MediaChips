/** Website demo build (MEDIA_CHIPS_DEMO=1): no backend, so settings and adding media are hidden. */
export const IS_DEMO_BUILD = Boolean(import.meta.env.MEDIA_CHIPS_DEMO)

/** Pages the demo does not show; a visit lands on Home instead. */
export function isDemoHiddenRoute(path: string): boolean {
  return IS_DEMO_BUILD && /^\/drive-spike(\/|$)/.test(path)
}

/** Settings tabs the demo keeps: language and the visual options, which only change this tab's view. */
export const DEMO_SETTINGS_TABS = ['general', 'appearance', 'viewing']
