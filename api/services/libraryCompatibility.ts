/**
 * Keeps the API away from a library this build cannot safely read or write.
 *
 * A library whose schema was written by a newer build must be rejected, not used: old filter,
 * delete and repair code running against an unknown schema can select and change the wrong rows.
 * While a block is set, the HTTP middleware answers library requests with 503 and only lets
 * through what the user needs to get out (switch library, restore a backup, read logs).
 */

export const LIBRARY_SCHEMA_NEWER_CODE = 'library_schema_newer'

export const LIBRARY_SCHEMA_NEWER_MESSAGE =
  'Library schema is newer than this application. Open it with a newer version or restore a compatible backup.'

export type LibraryBlock = {
  code: string
  message: string
  libraryId: string | null
}

export class LibrarySchemaNewerError extends Error {
  readonly code = LIBRARY_SCHEMA_NEWER_CODE

  constructor() {
    super(LIBRARY_SCHEMA_NEWER_MESSAGE)
    this.name = 'LibrarySchemaNewerError'
  }
}

let block: LibraryBlock | null = null

export function getLibraryBlock(): LibraryBlock | null {
  return block
}

/** Background workers (watchers, catalog sync) stand by while this is true. */
export function isLibraryBlocked(): boolean {
  return block !== null
}

export function clearLibraryBlock() {
  block = null
}

/** True when this bootstrap failure means the library must not be served. */
export function isLibraryIncompatibleError(error: unknown): boolean {
  return Boolean(error)
    && typeof error === 'object'
    && (error as {code?: unknown}).code === LIBRARY_SCHEMA_NEWER_CODE
}

/**
 * Records the outcome of opening a library. Incompatible libraries are blocked; any other
 * failure keeps the previous behaviour (logged, library still served) so a flaky repair step
 * does not lock users out of their data.
 */
export function recordLibraryBootstrapFailure(error: unknown, libraryId: string | null): boolean {
  if (!isLibraryIncompatibleError(error)) return false
  block = {
    code: LIBRARY_SCHEMA_NEWER_CODE,
    message: error instanceof Error ? error.message : LIBRARY_SCHEMA_NEWER_MESSAGE,
    libraryId,
  }
  return true
}

/**
 * Paths (lower-case, no trailing slash) that still work while the library is blocked.
 * Everything else under /api answers 503: listing, filtering and above all deleting.
 */
const ALLOWED_EXACT = new Set([
  '/api/ping',
  '/api/config',
  '/api/health',
  '/api/getmachineid',
  '/api/switch-database',
  '/api/update-config',
  '/api/task/getdatabasesizes',
  '/api/task/deletedb',
  '/api/task/duplicatedb',
])

const ALLOWED_PREFIXES = [
  '/api/auth/',
  '/api/logs',
  '/api/tasksbackups/',
]

export function isAllowedWhileLibraryBlocked(normalizedPath: string): boolean {
  if (ALLOWED_EXACT.has(normalizedPath)) return true
  return ALLOWED_PREFIXES.some((prefix) => normalizedPath.startsWith(prefix))
}
