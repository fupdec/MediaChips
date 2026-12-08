import type {SettingsState} from '@/types/settings'

const CHANNEL = 'mediachips-player-theme'
const themeKeys = [
  'darkMode', 'system_dark_mode', 'neutralTheme',
  'appColorLightPrimary', 'appColorLightSecondary',
  'appColorDarkPrimary', 'appColorDarkSecondary',
] as const satisfies readonly (keyof SettingsState)[]

type ThemeSettings = Pick<SettingsState, typeof themeKeys[number]>

export function publishPlayerTheme(settings: SettingsState): void {
  if (typeof BroadcastChannel === 'undefined') return
  const channel = new BroadcastChannel(CHANNEL)
  channel.postMessage(Object.fromEntries(themeKeys.map(key => [key, settings[key]])))
  channel.close()
}

export function subscribePlayerTheme(onTheme: (settings: ThemeSettings) => void): () => void {
  if (typeof BroadcastChannel === 'undefined') return () => {}
  const channel = new BroadcastChannel(CHANNEL)
  channel.onmessage = ({data}: MessageEvent<unknown>) => {
    if (!data || typeof data !== 'object') return
    const values = data as Record<string, unknown>
    if (!themeKeys.every(key => typeof values[key] === 'string')) return
    // Only theme preferences cross windows; never patch unrelated settings from a message.
    onTheme(Object.fromEntries(themeKeys.map(key => [key, values[key]])) as ThemeSettings)
  }
  return () => channel.close()
}
