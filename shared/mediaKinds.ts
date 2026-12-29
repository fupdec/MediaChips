export const mediaKinds = ['video', 'image', 'audio', 'text', 'comic', 'file'] as const
export type MediaKind = typeof mediaKinds[number]
type CatalogKind = {type?: string | null; custom?: boolean | null}
type KindLike = CatalogKind | string | null | undefined

export const normalizeMediaTypeKey = (value: unknown) => String(value || '').trim().toLowerCase()

export function getMediaTypeKey(value: KindLike): string {
  if (!value || typeof value === 'string') return normalizeMediaTypeKey(value)
  return normalizeMediaTypeKey(value.type) || (value.custom ? 'file' : '')
}

export function isMediaKind(value: unknown): value is MediaKind {
  return mediaKinds.some(kind => kind === value)
}

export const isManagedMediaType = (value: KindLike) => isMediaKind(getMediaTypeKey(value))
export const isEditableMediaType = (row: CatalogKind | null | undefined) => row != null
export const isBuiltInMediaType = (row: CatalogKind | null | undefined) => row?.custom === false

export function findBuiltInMediaTypeByKind<T extends CatalogKind>(rows: readonly T[] | null | undefined, kind: MediaKind) {
  return rows?.find(row => isBuiltInMediaType(row) && getMediaTypeKey(row) === kind)
}

export function listMediaTypeIdsByKind(rows: readonly (CatalogKind & {id: number})[], kind: MediaKind) {
  return rows.filter(row => getMediaTypeKey(row) === kind).map(row => row.id)
}
