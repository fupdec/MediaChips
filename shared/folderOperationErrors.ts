/** Refusals of file browser operations that the UI explains in the user's language. */
export const FOLDER_OPERATION_ERROR_CODES = [
  'outside_roots',
  'name_exists',
  'invalid_name',
  'media_type_rename',
  'no_permission',
  'no_space',
] as const

export type FolderOperationErrorCode = typeof FOLDER_OPERATION_ERROR_CODES[number]

/** System errors a user can do something about. */
const SYSTEM_CODES: Partial<Record<string, FolderOperationErrorCode>> = {
  EACCES: 'no_permission',
  EPERM: 'no_permission',
  EROFS: 'no_permission',
  ENOSPC: 'no_space',
  EDQUOT: 'no_space',
}

/** The code of a refusal, or undefined for anything the UI has no explanation for. */
export function folderOperationErrorCode(value: unknown): FolderOperationErrorCode | undefined {
  const code = (value as {code?: unknown} | null | undefined)?.code
  return FOLDER_OPERATION_ERROR_CODES.find((known) => known === code) ?? SYSTEM_CODES[String(code)]
}
