/**
 * Standalone drag image for tags dragged from the sidebar or the session-focus
 * tray. The native snapshot of a tiny list row / chip is hard to read and picks up
 * hover backgrounds, so build a clean pill instead.
 */

export interface TagDragGhostTag {
  name: string
  color?: string | null
  icon?: string | null
}

export interface TagDragGhostOptions {
  /** Second line, e.g. the tag category. */
  subtitle?: string | null
  /** Element the drag started from: theme CSS variables are read from it. */
  themeSource?: Element | null
}

const FALLBACK_SURFACE = '255, 255, 255'
const FALLBACK_ON_SURFACE = '33, 33, 33'
const FALLBACK_PRIMARY = '25, 118, 210'

function themeRgb(source: Element | null | undefined, name: string, fallback: string): string {
  if (!source || typeof window === 'undefined') return fallback
  const value = window.getComputedStyle(source).getPropertyValue(name).trim()
  return value || fallback
}

function css(el: HTMLElement, style: Partial<CSSStyleDeclaration>): HTMLElement {
  Object.assign(el.style, style)
  return el
}

export function buildTagDragGhost(
  tags: TagDragGhostTag[],
  options: TagDragGhostOptions = {},
): HTMLElement | null {
  const first = tags[0]
  if (!first || typeof document === 'undefined') return null

  const surface = themeRgb(options.themeSource, '--v-theme-surface', FALLBACK_SURFACE)
  const onSurface = themeRgb(options.themeSource, '--v-theme-on-surface', FALLBACK_ON_SURFACE)
  const primary = themeRgb(options.themeSource, '--v-theme-primary', FALLBACK_PRIMARY)
  const accent = first.color ? String(first.color) : `rgb(${primary})`

  // Transparent padding keeps the shadow inside the drag snapshot.
  const wrapper = css(document.createElement('div'), {
    position: 'fixed',
    top: '-10000px',
    left: '-10000px',
    padding: '6px 14px 14px 6px',
    pointerEvents: 'none',
    background: 'transparent',
    zIndex: '-1',
  })
  wrapper.className = 'tag-drag-ghost'

  const pill = css(document.createElement('div'), {
    display: 'inline-flex',
    alignItems: 'center',
    gap: '8px',
    maxWidth: '280px',
    padding: '5px 14px 5px 5px',
    borderRadius: '999px',
    background: `rgb(${surface})`,
    color: `rgb(${onSurface})`,
    border: `1px solid rgba(${primary}, 0.55)`,
    boxShadow: '0 6px 16px rgba(0, 0, 0, 0.28), 0 1px 3px rgba(0, 0, 0, 0.2)',
    font: '600 13px/1.2 system-ui, -apple-system, "Segoe UI", Roboto, sans-serif',
    boxSizing: 'border-box',
  })
  pill.className = 'tag-drag-ghost__pill'

  const badge = css(document.createElement('span'), {
    display: 'inline-flex',
    alignItems: 'center',
    justifyContent: 'center',
    flexShrink: '0',
    width: '24px',
    height: '24px',
    borderRadius: '50%',
    background: accent,
    color: '#fff',
    fontSize: '14px',
    boxShadow: 'inset 0 0 0 1px rgba(0, 0, 0, 0.12)',
  })
  const icon = document.createElement('i')
  icon.className = `mdi mdi-${first.icon ? String(first.icon) : 'tag'}`
  badge.appendChild(icon)
  pill.appendChild(badge)

  const text = css(document.createElement('span'), {
    display: 'flex',
    flexDirection: 'column',
    minWidth: '0',
  })
  const name = css(document.createElement('span'), {
    whiteSpace: 'nowrap',
    overflow: 'hidden',
    textOverflow: 'ellipsis',
  })
  name.className = 'tag-drag-ghost__name'
  name.textContent = String(first.name || '')
  text.appendChild(name)

  const subtitle = String(options.subtitle || '').trim()
  if (subtitle) {
    const sub = css(document.createElement('span'), {
      fontSize: '11px',
      fontWeight: '400',
      opacity: '0.65',
      whiteSpace: 'nowrap',
      overflow: 'hidden',
      textOverflow: 'ellipsis',
    })
    sub.className = 'tag-drag-ghost__subtitle'
    sub.textContent = subtitle
    text.appendChild(sub)
  }
  pill.appendChild(text)

  if (tags.length > 1) {
    const more = css(document.createElement('span'), {
      flexShrink: '0',
      padding: '1px 7px',
      borderRadius: '999px',
      background: `rgb(${primary})`,
      color: '#fff',
      fontSize: '11px',
      fontWeight: '700',
    })
    more.className = 'tag-drag-ghost__more'
    more.textContent = `+${tags.length - 1}`
    pill.appendChild(more)
  }

  wrapper.appendChild(pill)
  return wrapper
}

/** Build the ghost, hand it to the drag and drop it from the DOM right after. */
export function setTagDragImage(
  event: DragEvent,
  tags: TagDragGhostTag[],
  options: TagDragGhostOptions = {},
): boolean {
  const transfer = event.dataTransfer
  if (!transfer?.setDragImage) return false
  const ghost = buildTagDragGhost(tags, {
    ...options,
    themeSource: options.themeSource ?? (event.currentTarget instanceof Element ? event.currentTarget : null),
  })
  if (!ghost) return false
  document.body.appendChild(ghost)
  // Cursor sits on the colored badge, like holding the chip by its handle.
  transfer.setDragImage(ghost, 18, 18)
  setTimeout(() => ghost.remove(), 0)
  return true
}
