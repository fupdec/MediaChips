import {nativeTheme} from 'electron'
import {APP_MENU_THEMES, type AppMenuThemeMode} from '../shared/electron/appMenuState'

export type NativeThemeApi = {
  themeSource: 'system' | 'light' | 'dark'
}

/** Accept only the menu/theme modes; ignore junk from the renderer. */
export function parseNativeThemeSource(value: unknown): AppMenuThemeMode | null {
  return (APP_MENU_THEMES as readonly string[]).includes(value as string)
    ? value as AppMenuThemeMode
    : null
}

/**
 * Drive Electron's process-wide appearance (vibrancy, prefers-color-scheme, tray tint)
 * from the app theme so the macOS sidebar material follows Dark/Light/System.
 */
export function applyNativeThemeSource(
  value: unknown,
  theme: NativeThemeApi = nativeTheme,
): AppMenuThemeMode | null {
  const source = parseNativeThemeSource(value)
  if (!source) return null
  theme.themeSource = source
  return source
}
