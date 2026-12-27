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
}

export type SourceRootLinkReport = {
  linked: number
  alreadyLinked: number
  missing: number
  sizeMismatch: number
  occupied: number
  sampleMismatch: number
  ambiguous?: number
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
