import { useTheme } from 'vuetify'
import { useSettingsStore } from '@/stores/settings'
import type { SettingsState } from '@/types/settings'
import {
  derivePageBackground,
  deriveSurfaceBackground,
} from '@/utils/themeBackground'

export function resolveIsDarkMode(settings: SettingsState) {
  if (settings.system_dark_mode == '1') {
    return window.matchMedia(SYSTEM_DARK_QUERY).matches
  }
  return settings.darkMode == '1'
}

const SYSTEM_DARK_QUERY = '(prefers-color-scheme: dark)'

/**
 * Re-runs `onChange` whenever the OS switches between light and dark, so the
 * "sync with system" option follows the OS while the app is open, not just at startup.
 */
export function watchSystemColorScheme(onChange: () => void): () => void {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return () => {}
  const media = window.matchMedia(SYSTEM_DARK_QUERY)
  const listener = () => onChange()
  media.addEventListener('change', listener)
  return () => media.removeEventListener('change', listener)
}

export function applyAppThemeColors(theme: ReturnType<typeof useTheme>, settings: SettingsState) {
  const neutral = settings.neutralTheme === '1'
  document.documentElement.classList.toggle('theme-neutral', neutral)

  const lightColors = theme.themes.value.light.colors
  const darkColors = theme.themes.value.dark.colors

  theme.themes.value.light.colors = {
    ...lightColors,
    primary: settings.appColorLightPrimary,
    secondary: settings.appColorLightSecondary,
    background: derivePageBackground(neutral ? '' : settings.appColorLightPrimary, 'light'),
    surface: deriveSurfaceBackground(neutral ? '' : settings.appColorLightPrimary, 'light'),
  }
  theme.themes.value.dark.colors = {
    ...darkColors,
    primary: settings.appColorDarkPrimary,
    secondary: settings.appColorDarkSecondary,
    background: derivePageBackground(neutral ? '' : settings.appColorDarkPrimary, 'dark'),
    surface: deriveSurfaceBackground(neutral ? '' : settings.appColorDarkPrimary, 'dark'),
  }

  const mode = resolveIsDarkMode(settings) ? 'dark' : 'light'
  theme.change(mode)
}

export function useAppTheme() {
  const theme = useTheme()
  const settings = useSettingsStore()

  function applyTheme() {
    applyAppThemeColors(theme, settings)
  }

  return { applyTheme, resolveIsDarkMode }
}