import {normalizeCategoryKind} from '@shared/categoryKind'

const text = (value: unknown) => String(value ?? '')

/**
 * Comparable state of the field settings form. The nested settings panels fill in defaults (0/1 → boolean, empty
 * replace → $1, …) right after mounting; that must not look like an edit by the user.
 */
export function metaFormSnapshot(form: Record<string, unknown>, defaults: Record<string, unknown>) {
  const result: Record<string, unknown> = {}
  for (const [key, fallback] of Object.entries(defaults)) {
    const value = form[key] ?? fallback
    result[key] = typeof fallback === 'boolean' ? Boolean(value) : value
  }
  result.pathRegexReplace = text(form.pathRegexReplace) || '$1'
  // Same legacy rule as in MetaSettingsArray: a stored pattern without the flag means extraction is on.
  result.pathRegexEnabled = Boolean(form.pathRegexEnabled ?? text(form.pathRegex).trim())
  result.categoryKind = normalizeCategoryKind(form.categoryKind)
  result.birthDateMetaId = form.birthDateMetaId ?? null
  return result
}
