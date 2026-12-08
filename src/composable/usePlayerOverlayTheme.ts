import {computed, inject, provide, type ComputedRef, type InjectionKey} from 'vue'
import {useTheme} from 'vuetify'
import {useRoute} from 'vue-router'
import {isStandalonePlayerRoute} from '@/utils/playerWindow'
import {resolvePlayerOverlayTheme} from '@/utils/playerOverlayTheme'

export const PLAYER_OVERLAY_THEME_KEY: InjectionKey<ComputedRef<'dark' | 'light'>> = Symbol('playerOverlayTheme')

export function usePlayerOverlayTheme(): ComputedRef<'dark' | 'light'> {
  const route = useRoute()
  const theme = useTheme()
  return computed(() => resolvePlayerOverlayTheme({
    standalone: isStandalonePlayerRoute(route),
    appDark: theme.global.current.value.dark,
  }))
}

/** Provide once near the player root so transport controls can share the overlay mode. */
export function providePlayerOverlayTheme(): ComputedRef<'dark' | 'light'> {
  const overlayTheme = usePlayerOverlayTheme()
  provide(PLAYER_OVERLAY_THEME_KEY, overlayTheme)
  return overlayTheme
}

export function injectPlayerOverlayTheme(): ComputedRef<'dark' | 'light'> {
  return inject(PLAYER_OVERLAY_THEME_KEY, null) ?? usePlayerOverlayTheme()
}

export function injectPlayerOverlayDark(): ComputedRef<boolean> {
  const overlayTheme = injectPlayerOverlayTheme()
  return computed(() => overlayTheme.value === 'dark')
}
