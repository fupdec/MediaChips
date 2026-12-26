const STORAGE_KEY = 'mediachips.organizeByTag.prefs'

export type OrganizeByTagPrefs = {
  root: string
  metaIds: number[]
}

export type OrganizeMoveItem = {
  id: number
  folder: string
  organize: {root: string; source: string}
}

type MediaLike = {
  id?: number
  path?: string
  tags?: Array<{metaId?: number; tagId?: number}>
}

type TagLike = {
  id?: number
  name?: string
}

export function loadOrganizeByTagPrefs(): OrganizeByTagPrefs | null {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (!raw) return null
    const parsed = JSON.parse(raw) as Partial<OrganizeByTagPrefs>
    const root = String(parsed.root || '').trim()
    const metaIds = Array.isArray(parsed.metaIds)
      ? parsed.metaIds.map(Number).filter((id) => Number.isFinite(id) && id > 0)
      : []
    if (!root || !metaIds.length) return null
    return {root, metaIds}
  } catch {
    return null
  }
}

export function saveOrganizeByTagPrefs(prefs: OrganizeByTagPrefs): void {
  const root = String(prefs.root || '').trim()
  const metaIds = [...new Set(
    (prefs.metaIds || []).map(Number).filter((id) => Number.isFinite(id) && id > 0),
  )]
  if (!root || !metaIds.length) return
  localStorage.setItem(STORAGE_KEY, JSON.stringify({root, metaIds}))
}

export function hasOrganizeByTagPrefs(prefs: OrganizeByTagPrefs | null | undefined): boolean {
  return Boolean(prefs?.root?.trim() && prefs.metaIds?.length)
}

type PlanOptions = {
  ids: number[]
  root: string
  metaIds: number[]
  mediaById: Map<number, MediaLike>
  tagsById: Map<number, TagLike>
}

const absolute = /^(?:\/|[a-z]:[\\/]|\\\\[^\\]+\\[^\\]+)/i
const invalidName = /[<>:"/\\|?*\p{Cc}]|[. ]$|^(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/iu

export function planTagMoves(options: PlanOptions) {
  const root = options.root.trim()
  const separator = root.includes('\\') ? '\\' : '/'
  const targets = new Set<string>()
  const duplicates = new Set<string>()
  const rows = [...new Set(options.ids)].map(id => {
    const item = options.mediaById.get(id)
    const source = item?.path || ''
    const skip = (reason: 'unavailable' | 'missing' | 'ambiguous' | 'unsafe' | 'unchanged') =>
      ({id, source, reason, target: '', move: null})
    if (!absolute.test(root) || !absolute.test(source) || source.includes('!/')) return skip('unavailable')
    const parts: string[] = []
    for (const metaId of options.metaIds) {
      const links = new Set(item?.tags?.filter(link => Number(link.metaId) === metaId).map(link => Number(link.tagId)))
      if (!links.size) continue
      if (links.size > 1) return skip('ambiguous')
      const name = options.tagsById.get([...links][0]!)?.name
      if (!name?.trim() || name !== name.trim() || invalidName.test(name)) return skip('unsafe')
      parts.push(name)
    }
    if (!parts.length) return skip('missing')
    const folder = [root.replace(/[/\\]+$/, ''), ...parts].join(separator)
    const target = folder + separator + source.split(/[/\\]/).pop()
    const key = target.normalize().toLowerCase()
    if (targets.has(key)) duplicates.add(key)
    targets.add(key)
    if (target === source) return skip('unchanged')
    return {id, source, target, reason: null, move: {id, folder, organize: {root, source}}}
  })
  return rows.map(row => row.move && duplicates.has(row.target.normalize().toLowerCase())
    ? {...row, reason: 'collision' as const, move: null}
    : row)
}

export function buildOrganizeMoveItems(options: PlanOptions): OrganizeMoveItem[] {
  return planTagMoves(options).flatMap(row => row.move ? [row.move] : [])
}
