export type StorageAliasKind = 'local' | 'nas' | 'gdrive' | 'onedrive' | 'dropbox'

export type StorageAliasInput = {
  kind: StorageAliasKind
  connectionId?: string | null
  rootKey: string
}

export type StorageSourceAlias = StorageAliasInput & {
  id: string
  sourceId: string
}

export type StorageSource = {
  id: string
  name: string
  preferredAliasId: string | null
  aliases: StorageSourceAlias[]
}

export type SourceRootMapInput = {
  left: StorageAliasInput
  right: StorageAliasInput
  name?: string
  /** Match library records on the left against files on the right. Auto chooses the side recorded in the library. */
  direction?: 'forward' | 'auto'
  /** Also accept moved files (same name and size) and files with another size at the same relative path. */
  loose?: boolean
}

export type SourceRootLinkStatus = 'linked' | 'already_linked' | 'missing' | 'size_mismatch' | 'occupied' | 'sample_mismatch' | 'ambiguous'

export type SourceRootLinkItem = {
  mediaId: number
  relativePath: string
  fromPath: string
  toPath: string
  status: SourceRootLinkStatus
  size?: number
  otherSize?: number
  /** What differs in a non-strict match: the file size or the folder. */
  difference?: 'size' | 'path'
}

export type SourceRootLinkReport = {
  linked: number
  alreadyLinked: number
  missing: number
  sizeMismatch: number
  occupied: number
  sampleMismatch: number
  ambiguous?: number
  /** How many of the linked files are non-strict matches. */
  inexact?: number
  items: SourceRootLinkItem[]
  truncated: boolean
}

export type SourceRootPreview = SourceRootLinkReport & {
  sourceId?: string
  left: StorageAliasInput
  right: StorageAliasInput
}

export type SourceRootSuggestion = {
  id: string
  left: StorageAliasInput
  right: StorageAliasInput
  matchCount: number
  localCount: number
  remoteCount: number
  overlap: number
  state: 'pending' | 'dismissed' | 'accepted'
  /** The right side contains the library records when the left side has none. */
  reversed?: boolean
}

export type SourceRootReplaceMissing = {
  /** Path relative to both roots. */
  path: string
  reason: 'missing' | 'size' | 'unreadable'
  savedSize?: number
  foundSize?: number
}

/** Replacing a root rewrites saved paths only; a few files are looked up to confirm the new root. */
export type SourceRootReplacePreview = {
  /** Library files whose path will change. */
  total: number
  /** Files left alone because another card already uses the new path. */
  occupied: number
  checked: number
  found: number
  /** Sampled files that were not confirmed in the new location. */
  missing: SourceRootReplaceMissing[]
  example?: {from: string; to: string}
}

export type SourceRootReplaceResult = {updated: number; occupied: number; checked: number; found: number}
