import {folderOperationErrorCode, type FolderOperationErrorCode} from '@shared/folderOperationErrors'
import {getApiErrorMessage} from '@/types/vue'

type Translate = (key: string) => string

const MESSAGE_KEYS: Record<FolderOperationErrorCode, string> = {
  outside_roots: 'folders_browser.error_outside_roots',
  name_exists: 'folders_browser.error_name_exists',
  invalid_name: 'folders_browser.name_invalid',
  media_type_rename: 'folders_browser.error_media_type_rename',
  no_permission: 'folders_browser.error_no_permission',
  no_space: 'folders_browser.error_no_space',
}

/** Why a file browser request failed: a translated refusal, else the server message, else the fallback. */
export function folderOperationErrorText(error: unknown, t: Translate, fallback: string): string {
  const data = (error as {response?: {data?: {message?: unknown}}} | null)?.response?.data
  const code = folderOperationErrorCode(data)
  if (code) return t(MESSAGE_KEYS[code])
  return typeof data?.message === 'string' && data.message.trim() ? data.message.trim() : getApiErrorMessage(error, fallback)
}

/** The reason shared by all failed entries. Empty when they differ or one is not a known refusal. */
export function failedEntriesReason(failed: Array<{code?: unknown}> | undefined, t: Translate): string {
  const codes = new Set((failed || []).map(folderOperationErrorCode))
  const [code] = codes
  return codes.size === 1 && code ? t(MESSAGE_KEYS[code]) : ''
}
