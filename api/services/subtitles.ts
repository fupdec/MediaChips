import {lstat, readFile, readdir} from 'node:fs/promises'
import path from 'node:path'
import {HttpError} from '../types/errors'
import {
  MAX_SUBTITLE_BYTES,
  MAX_SUBTITLE_TRACKS,
  matchSubtitleFileName,
  sortSubtitleTracks,
  type SubtitleFile,
  type SubtitleTrack,
} from '../../shared/subtitles'
import {decodeTextBytes} from '../../shared/textDecoding'

/** Subtitle files next to the video, named after it. */
export async function listSubtitleTracks(mediaFilePath: string): Promise<SubtitleTrack[]> {
  const directory = path.dirname(mediaFilePath)
  const baseName = path.parse(mediaFilePath).name
  let names: string[]
  try {
    names = await readdir(directory)
  } catch {
    return []
  }
  const tracks = names
    .map(name => matchSubtitleFileName(baseName, name))
    .filter((track): track is SubtitleTrack => track != null)
  return sortSubtitleTracks(tracks).slice(0, MAX_SUBTITLE_TRACKS)
}

/** Reads one listed track; names that are not in the listing (paths, other files) are never opened. */
export async function readSubtitleFile(mediaFilePath: string, name: string): Promise<SubtitleFile | null> {
  if (path.basename(name) !== name) return null
  const track = (await listSubtitleTracks(mediaFilePath)).find(item => item.name === name)
  if (!track) return null
  const filePath = path.join(path.dirname(mediaFilePath), track.name)
  const info = await lstat(filePath)
  if (!info.isFile()) return null
  if (info.size > MAX_SUBTITLE_BYTES) throw new HttpError(413, 'Subtitle file is too large')
  return {name: track.name, format: track.format, text: decodeTextBytes(await readFile(filePath))}
}
