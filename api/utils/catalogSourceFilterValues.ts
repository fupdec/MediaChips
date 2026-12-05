export function isCatalogSourceParam(param: unknown): boolean {
  return param === 'source' || param === 'availability'
}

/** These array filters store string tokens in filterRows.val, never tag IDs. */
export function parseCatalogSourceFilterValues(value: unknown): string[] {
  if (typeof value === 'string') {
    try { value = JSON.parse(value) } catch { return [] }
  }
  return Array.isArray(value)
    ? [...new Set(value.filter((entry): entry is string => typeof entry === 'string' && !!entry))]
    : []
}

export const CATALOG_CONNECTION_PREFIX = 'connection:'

const isConnectionToken = (value: string) => value.startsWith(CATALOG_CONNECTION_PREFIX)

/**
 * Splits selected source values into kinds (`gdrive`, `local`, ...) and connections (`connection:<id>`).
 * A remote card carries one token of each kind, so "only" compares each group against the card's tokens of the
 * same group; otherwise "only Google Drive" could never match a Drive card that also has `connection:google-drive`.
 */
export function splitCatalogSourceValues(values: string[]): Array<{connections: boolean; values: string[]}> {
  const kinds = values.filter(value => !isConnectionToken(value))
  const connections = values.filter(isConnectionToken)
  return [
    ...(kinds.length ? [{connections: false, values: kinds}] : []),
    ...(connections.length ? [{connections: true, values: connections}] : []),
  ]
}

/** JS twin of the SQL "only" clause for the `source` filter. */
export function catalogSourceOnlyMatch(tokens: unknown[], values: string[]): boolean {
  const groups = splitCatalogSourceValues(values)
  if (!groups.length) return false
  const own = [...new Set(tokens.filter((token): token is string => typeof token === 'string'))]
  return groups.every(group => {
    const same = own.filter(token => isConnectionToken(token) === group.connections)
    return same.length === group.values.length && group.values.every(value => same.includes(value))
  })
}
