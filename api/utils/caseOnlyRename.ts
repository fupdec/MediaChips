import fsp from 'fs/promises'
import path from 'path'

const foldName = (name: string) => name.normalize('NFC').toLowerCase()

/**
 * True when "new" is the same directory entry as "old", spelled differently (`photo.jpg` ->
 * `Photo.jpg`). macOS and Windows ignore case, so the new name looks taken by the very file
 * that is being renamed. On a case-sensitive disk two such names are two files: false.
 */
export async function isCaseOnlyRename(oldPath: string, newPath: string): Promise<boolean> {
  const source = path.resolve(oldPath)
  const target = path.resolve(newPath)
  if (source === target || path.dirname(source) !== path.dirname(target)) return false
  if (foldName(path.basename(source)) !== foldName(path.basename(target))) return false
  try {
    const [sourceStat, targetStat] = await Promise.all([
      fsp.lstat(source, {bigint: true}),
      fsp.lstat(target, {bigint: true}),
    ])
    if (sourceStat.dev !== targetStat.dev || sourceStat.ino !== targetStat.ino) return false
    // Two hard links to one file also share the inode, but then both names are listed.
    const wanted = path.basename(target)
    return !(await fsp.readdir(path.dirname(target))).includes(wanted)
  } catch {
    return false
  }
}
