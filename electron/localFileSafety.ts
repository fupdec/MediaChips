import {extensionOf} from '../api/services/launchablePath'

export {isLaunchablePath} from '../api/services/launchablePath'

const PREVIEW_IMAGE_EXTENSIONS = new Set(['.png', '.jpg', '.jpeg', '.webp', '.gif', '.bmp', '.avif'])

/** Drag previews only ever read thumbnails; anything else stays unreadable from the renderer. */
export function isPreviewImagePath(target: string): boolean {
  return PREVIEW_IMAGE_EXTENSIONS.has(extensionOf(target))
}
