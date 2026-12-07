/**
 * Mount point a file path lives on, when it is one that can disappear as a whole:
 * an external or network drive. Checking it first lets a grid mark every file on an
 * unplugged drive / offline NAS share as missing with one filesystem call instead of
 * one per card, and keeps a hung share from tying up a thread per file.
 *
 * Returns null for paths on the system disk (nothing to gain) and for anything that is
 * not a plain absolute filesystem path (URLs, virtual ZIP entries, remote sources).
 */
export function getVolumeRoot(filePath: string | null | undefined): string | null {
  if (typeof filePath !== 'string' || !filePath) return null

  // Windows UNC share: \\server\share\... (also accepts forward slashes)
  const unc = filePath.match(/^([\\/]{2}[^\\/]+[\\/][^\\/]+)(?:[\\/]|$)/)
  if (unc && !filePath.startsWith('//?/') && !filePath.startsWith('\\\\?\\')) {
    return unc[1]
  }

  // Windows drive letter other than the system drive C:.
  const drive = filePath.match(/^([A-Za-z]):[\\/]/)
  if (drive) {
    const letter = drive[1].toUpperCase()
    return letter === 'C' ? null : `${letter}:\\`
  }

  // macOS external volumes.
  const volumes = filePath.match(/^\/Volumes\/[^/]+(?=\/|$)/)
  if (volumes) return volumes[0]

  // Linux removable media and manual mounts.
  const linuxUserMedia = filePath.match(/^\/(?:run\/)?media\/[^/]+\/[^/]+(?=\/|$)/)
  if (linuxUserMedia) return linuxUserMedia[0]
  const linuxMnt = filePath.match(/^\/mnt\/[^/]+(?=\/|$)/)
  if (linuxMnt) return linuxMnt[0]

  return null
}
