import fs from 'node:fs'

/**
 * Whether a ZIP backup holds only db.sqlite. Reads just the end of the archive and one directory
 * entry, so listing backups stays cheap even when full archives contain hundreds of thousands of
 * pictures. The content decides, which also covers imported archives that were renamed.
 */
export function isDatabaseOnlyBackup(file: string): boolean {
  let fd: number | undefined
  try {
    if (!fs.statSync(file).isFile()) return false
    fd = fs.openSync(file, 'r')
    const handle = fd
    const size = fs.fstatSync(handle).size
    const read = (position: number, length: number): Buffer => {
      if (!Number.isSafeInteger(position) || position < 0 || length < 0 || position + length > size) {
        throw new Error('Invalid ZIP archive')
      }
      const buffer = Buffer.alloc(length)
      if (fs.readSync(handle, buffer, 0, length, position) !== length) throw new Error('Invalid ZIP archive')
      return buffer
    }
    if (size < 22) return false

    let tailSize = 22
    let tail = read(size - tailSize, tailSize)
    let end = tail.readUInt32LE(0) === 0x06054b50 && tail.readUInt16LE(20) === 0 ? 0 : -1
    if (end < 0) {
      tailSize = Math.min(size, 65557)
      tail = read(size - tailSize, tailSize)
      for (let i = tail.length - 22; i >= 0; i--) {
        if (tail.readUInt32LE(i) === 0x06054b50 && i + 22 + tail.readUInt16LE(i + 20) === tail.length) {
          end = i
          break
        }
      }
    }
    if (end < 0) return false

    let entries = tail.readUInt16LE(end + 10)
    let directorySize = tail.readUInt32LE(end + 12)
    let directoryOffset = tail.readUInt32LE(end + 16)
    if (entries === 0xffff || directorySize === 0xffffffff || directoryOffset === 0xffffffff) {
      const locator = read(size - tailSize + end - 20, 20)
      if (locator.readUInt32LE(0) !== 0x07064b50) return false
      const zip64 = read(Number(locator.readBigUInt64LE(8)), 56)
      if (zip64.readUInt32LE(0) !== 0x06064b50) return false
      entries = Number(zip64.readBigUInt64LE(32))
      directorySize = Number(zip64.readBigUInt64LE(40))
      directoryOffset = Number(zip64.readBigUInt64LE(48))
    }
    if (entries !== 1) return false

    const name = 'db.sqlite'
    if (directorySize < 46 + name.length) return false
    const entry = read(directoryOffset, 46 + name.length)
    return entry.readUInt32LE(0) === 0x02014b50
      && entry.readUInt16LE(28) === name.length
      && entry.toString('utf8', 46) === name
  } catch {
    // An unreadable archive is still listed so the user can delete it.
    return false
  } finally {
    if (fd !== undefined) fs.closeSync(fd)
  }
}
