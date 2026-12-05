import {useAppStore} from '@/stores/app'

export function isAppWindowFocused(): boolean {
  return useAppStore().window.focused
}

export function setAppWindowFocused(focused: boolean): void {
  const store = useAppStore()
  if (store.window.focused !== focused) {
    store.window.focused = focused
  }
}

export function syncAppWindowFocusedFromDocument(): void {
  // document.hasFocus() is false with DevTools and previously blocked hover.
  setAppWindowFocused(!document.hidden)
}

/**
 * Root class while the window is in the background. The Electron windows run with
 * backgroundThrottling off, so app.scss pauses CSS animations under this class: otherwise an
 * endless spinner keeps the GPU process drawing every frame while nobody looks at the window.
 */
export const WINDOW_BACKGROUND_CLASS = 'app-window-background'

export function syncWindowBackgroundClass(focused: boolean, root: HTMLElement = document.documentElement): void {
  root.classList.toggle(WINDOW_BACKGROUND_CLASS, !focused)
}
