export type PendingCrumbRoot = {path: string; name: string}
export type PendingCrumb = {path: string; name: string}

function decodeSegment(segment: string): string {
  try { return decodeURIComponent(segment) } catch { return segment }
}

/**
 * Breadcrumbs for a folder that is still loading, built from the requested path alone
 * (the server breadcrumbs only arrive with the listing). `roots` are known places;
 * the longest one that is a prefix of the target becomes the first crumb, so a network
 * connection shows its name instead of an opaque id.
 */
export function pendingFolderCrumbs(target: string, roots: PendingCrumbRoot[]): PendingCrumb[] {
  const trim = (value: string) => value.replace(/[/\\]+$/, '')
  const isUnder = (path: string, root: string) => {
    const base = trim(root)
    return path === base || path.startsWith(`${base}/`) || path.startsWith(`${base}\\`)
  }
  const clean = trim(target)
  const root = roots
    .filter(item => item.path && isUnder(clean, item.path))
    .sort((a, b) => trim(b.path).length - trim(a.path).length)[0]

  const rootPath = root ? trim(root.path) : ''
  // Without a known root the raw path can be opaque (connection ids), so only the leaf is shown.
  if (!root) return [{path: target, name: decodeSegment(clean.split(/[/\\]/).pop() || clean)}]
  const rest = clean.slice(rootPath.length).split(/[/\\]+/).filter(Boolean)
  const crumbs: PendingCrumb[] = []
  let cursor = rootPath
  if (root) {
    crumbs.push({path: root.path, name: root.name})
  }
  const separator = clean.includes('\\') && !clean.includes('/') ? '\\' : '/'
  for (const segment of rest) {
    cursor = cursor ? `${cursor}${separator}${segment}` : segment
    crumbs.push({path: cursor, name: decodeSegment(segment)})
  }
  return crumbs
}
