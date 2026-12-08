export type TagSearchEnterAction<T> =
  | {type: 'open'; tag: T}
  | {type: 'create'}
  | {type: 'noop'}

/**
 * Decide what Enter does in the sidebar tag search.
 * Prefer opening a single match over creating a new tag, so partial
 * queries don't accidentally create near-duplicates.
 */
export function resolveTagSearchEnter<T>(options: {
  matchedTags: T[]
  canCreate: boolean
}): TagSearchEnterAction<T> {
  const matched = options.matchedTags
  if (matched.length === 1) return {type: 'open', tag: matched[0]}
  if (matched.length > 1) return {type: 'noop'}
  if (options.canCreate) return {type: 'create'}
  return {type: 'noop'}
}
