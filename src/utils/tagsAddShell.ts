import type { OpenTagsAddWithNamesEvent } from '@shared/api/responses'

type TagsAddPayload = OpenTagsAddWithNamesEvent | string[] | undefined

let pendingOpen: TagsAddPayload | null = null

/** Queue an open until TagsAdd mounts and registers its app-shell handler. */
export function stashOpenTagsAdd(payload: TagsAddPayload) {
  pendingOpen = payload
}

export function takeStashedOpenTagsAdd(): TagsAddPayload | null {
  const next = pendingOpen
  pendingOpen = null
  return next
}
