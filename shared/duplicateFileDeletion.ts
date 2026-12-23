/** Why a duplicate file was kept. Sent as `code` in the error response. */
export type DuplicateKeptReason =
  /** The contents are not identical, although the name, size or fingerprint matched. */
  | 'different'
  /** The file belongs to a media card, so deleting it would break the card. */
  | 'in_library'
  /** Both paths lead to one file: there is no second copy. */
  | 'same_file'
  /** The file or the copy that has to stay is not there. */
  | 'missing'
  /** Remote, inside a ZIP archive or outside the folders the app may delete from. */
  | 'protected'

export interface DuplicateFileDeletion {
  /** The file to delete. */
  path: string
  /** The identical copy that stays. */
  keepPath: string
  /** The card that uses `path` and has to switch to `keepPath` first. */
  mediaId?: number
}
