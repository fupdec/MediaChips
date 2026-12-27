import fs from 'fs'

function resolveBundledBinary(modulePath: string | null | undefined): string {
  if (!modulePath) return modulePath as string

  const candidates = [modulePath]

  if (modulePath.includes('app.asar')) {
    candidates.unshift(modulePath.replace('app.asar', 'app.asar.unpacked'))
  }

  for (const candidate of candidates) {
    if (fs.existsSync(candidate)) {
      return candidate
    }
  }

  return modulePath
}

function existingEnvPath(envName: string): string | null {
  const fromEnv = process.env[envName]
  if (fromEnv && fs.existsSync(fromEnv)) {
    return fromEnv
  }

  return null
}

function getFfmpegPath(): string {
  // Docker sets FFMPEG_PATH to the distro binary and can omit ffmpeg-static.
  const fromEnv = existingEnvPath('FFMPEG_PATH')
  if (fromEnv) return fromEnv

  return resolveBundledBinary(require('ffmpeg-static'))
}

function getFfprobePath(): string {
  // Docker sets FFPROBE_PATH to the distro binary and can omit ffprobe-static.
  const fromEnv = existingEnvPath('FFPROBE_PATH')
  if (fromEnv) return fromEnv

  return resolveBundledBinary(require('ffprobe-static').path)
}

export {
  getFfmpegPath,
  getFfprobePath,
  resolveBundledBinary,
}
