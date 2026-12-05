import path from 'path'
import { normalizeMediaPath } from './normalizeUserPath'

const escapeLike = (value: string) => value.replace(/[\\%_]/g, (char) => `\\${char}`)

/**
 * LIKE patterns for every file under a folder. The folder part is escaped, so "my_stuff"
 * no longer matches "myXstuff" (which also leaked folder tags to the wrong files).
 * Use them as `column LIKE pattern ESCAPE '\\'`.
 */
export function buildFolderPathLikePatterns(folderPath: string): string[] {
  const normalized = normalizeMediaPath(folderPath).replace(/[\\/]+$/, '')
  if (!normalized) return []

  const patterns = new Set<string>()
  for (const sep of ['/', '\\']) {
    patterns.add(`${escapeLike(normalized + sep)}%`)
  }

  const resolved = path.resolve(normalized).replace(/[\\/]+$/, '')
  if (resolved !== normalized) {
    for (const sep of ['/', '\\']) {
      patterns.add(`${escapeLike(resolved + sep)}%`)
    }
  }

  return [...patterns]
}
