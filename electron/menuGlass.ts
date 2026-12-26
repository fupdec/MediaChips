import type {App, WebContents} from 'electron'

/** Set on <html> when menus must be solid; styled in src/assets/styles/app.scss. */
export const NO_MENU_GLASS_CLASS = 'no-menu-glass'

/** Blur is only trusted (and cheap) when Chromium composites on the GPU. */
export function menuGlassSupported(status: {gpu_compositing?: string}): boolean {
  return String(status.gpu_compositing || '').startsWith('enabled')
}

type GlassApp = Pick<App, 'on' | 'getGPUFeatureStatus'>

/**
 * Keeps every window in step with the GPU state: broken drivers, VMs, MEDIA_CHIPS_DISABLE_GPU, or a
 * GPU process that crashes mid-session and leaves Chromium on software rendering.
 */
export function watchMenuGlass(app: GlassApp, allContents: () => WebContents[]) {
  const apply = (contents: WebContents) => {
    if (contents.isDestroyed() || contents.getType() !== 'window') return
    const solid = !menuGlassSupported(app.getGPUFeatureStatus())
    contents.executeJavaScript(`document.documentElement.classList.toggle('${NO_MENU_GLASS_CLASS}', ${solid}); undefined`)
      .catch(() => { /* the page is navigating or closing; dom-ready applies it again */ })
  }
  app.on('web-contents-created', (_event, contents) => {
    contents.on('dom-ready', () => apply(contents))
  })
  app.on('gpu-info-update', () => {
    // Pages still loading get the class from dom-ready.
    for (const contents of allContents()) if (!contents.isDestroyed() && !contents.isLoadingMainFrame()) apply(contents)
  })
}
