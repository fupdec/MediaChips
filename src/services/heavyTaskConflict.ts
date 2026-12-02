/**
 * Which user-started heavy operations may run at the same time.
 * Two tasks conflict when they are the same kind, when either is exclusive,
 * or when they share a resource group.
 */
export type HeavyTaskGroup = 'exclusive' | 'files' | 'processing' | 'ml' | 'metadata'

export const HEAVY_TASK_GROUPS = {
  /** Wipes the library. */
  libraryReset: ['exclusive'],
  /** Runs thumbnail, fingerprint, codec and CLIP passes itself. */
  libraryHealthFix: ['processing', 'ml'],
  mediaAdding: ['files', 'processing'],
  remoteImport: ['files', 'processing'],
  findMissing: ['files'],
  moving: ['files', 'processing'],
  videoImages: ['processing'],
  /** Post-import enhance; releases its slot before the final organize (move) step. */
  smartLibraryWizard: ['processing', 'ml'],
  autoChapters: ['processing', 'ml'],
  'backfill:contentHash': ['processing'],
  'backfill:oshash': ['processing'],
  'backfill:fingerprint': ['processing'],
  'backfill:visualHash': ['processing'],
  'backfill:videoCodec': ['processing'],
  'backfill:clipEmbedding': ['ml'],
  'backfill:mediaCreated': [],
  faceDetection: ['ml'],
  tagImageUpscale: ['ml'],
  parseLibraryTags: ['metadata'],
  scraperBatch: ['metadata'],
  sceneScraperBatch: ['metadata'],
  tmdbPersonBatch: ['metadata'],
  markClipsExport: [],
} as const satisfies Record<string, readonly HeavyTaskGroup[]>

export type HeavyTaskKind = keyof typeof HEAVY_TASK_GROUPS

export const HEAVY_TASK_KINDS = Object.keys(HEAVY_TASK_GROUPS) as HeavyTaskKind[]

export function heavyTasksConflict(a: HeavyTaskKind, b: HeavyTaskKind): boolean {
  if (a === b) return true
  const groupsA: readonly HeavyTaskGroup[] = HEAVY_TASK_GROUPS[a]
  const groupsB: readonly HeavyTaskGroup[] = HEAVY_TASK_GROUPS[b]
  if (groupsA.includes('exclusive') || groupsB.includes('exclusive')) return true
  return groupsA.some(group => groupsB.includes(group))
}

/** The first running kind that blocks `candidate`, or null when it may start. */
export function findHeavyTaskConflict(running: Iterable<HeavyTaskKind>, candidate: HeavyTaskKind): HeavyTaskKind | null {
  for (const kind of running) {
    if (heavyTasksConflict(kind, candidate)) return kind
  }
  return null
}
