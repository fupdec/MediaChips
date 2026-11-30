/** What a tag category describes. Pages use it to show kind-specific fields (e.g. age for people). */
export const CATEGORY_KINDS = ['generic', 'person'] as const

export type CategoryKind = typeof CATEGORY_KINDS[number]

export const DEFAULT_CATEGORY_KIND: CategoryKind = 'generic'

/** Unknown or missing values fall back to the generic kind so older data stays valid. */
export function normalizeCategoryKind(value: unknown): CategoryKind {
  return (CATEGORY_KINDS as readonly string[]).includes(value as string)
    ? value as CategoryKind
    : DEFAULT_CATEGORY_KIND
}
