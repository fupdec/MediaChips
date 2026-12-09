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
  studioScraperBatch: ['metadata'],
  tmdbPersonBatch: ['metadata'],
  markClipsExport: [],
  /** A ZIP backup of a library: one at a time, never during a library reset. */
  libraryBackup: [],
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

/** Header that tells the server which browser tab (or window) a request comes from. */
export const HEAVY_TASK_CLIENT_HEADER = 'X-MediaChips-Client'

/** A lease the client holds dies this long after its last renewal (closed tab, crash). */
export const HEAVY_TASK_LEASE_TTL_MS = 3 * 60_000
/** Clients renew well inside the TTL; hidden tabs may run timers only once a minute. */
export const HEAVY_TASK_LEASE_RENEW_MS = 30_000

export const HEAVY_TASK_BUSY_CODE = 'heavy_task_busy'

/** Body of a 409 when a conflicting heavy task already runs for another client. */
export interface HeavyTaskBusyResponse {
  code: typeof HEAVY_TASK_BUSY_CODE
  message: string
  kind: HeavyTaskKind
  blockedBy: HeavyTaskKind
}

export interface HeavyTaskLeaseResponse {
  token: string
  ttlMs: number
}

export function isHeavyTaskKind(value: unknown): value is HeavyTaskKind {
  return typeof value === 'string' && Object.prototype.hasOwnProperty.call(HEAVY_TASK_GROUPS, value)
}
