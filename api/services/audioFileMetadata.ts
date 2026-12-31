import type {IAudioMetadata, IPicture} from 'music-metadata'
import type {AudioMetadataResult} from '../types/mediaPostProcess'
import {isUsableDuration} from '../utils/ffprobeMath'

type MusicMetadataModule = typeof import('music-metadata')

let musicMetadataModule: Promise<MusicMetadataModule> | null = null

function loadMusicMetadata(): Promise<MusicMetadataModule> {
  // music-metadata is an ES module without top-level await: the `require()` that tsc CJS makes of this
  // `import()` loads it on Node 22.12+ (server) and on Electron's Node 24. Loaded on first use only.
  musicMetadataModule ??= import('music-metadata')
  return musicMetadataModule
}

const firstText = (...values: Array<string | undefined>): string | null => {
  for (const value of values) {
    const text = String(value ?? '').trim()
    if (text) return text
  }
  return null
}

/**
 * The artist credit. A file with several separate artist values and no credit of its own gets `artist` set to the
 * first value only; join them again then. ID3v2.2/2.3 store them as one '/'-separated text ("AC/DC"), so rejoin with
 * '/'; other tags (Vorbis, APE) hold repeated fields, joined with ';' as ffprobe reports them.
 * A real credit ("A & B") is kept as written.
 */
function artistCredit({common, format}: Pick<IAudioMetadata, 'common' | 'format'>): string | null {
  const artists = common.artists ?? []
  if (artists.length > 1 && common.artist === artists[0]) {
    const id3v2Slash = format.tagTypes?.some((type) => type === 'ID3v2.2' || type === 'ID3v2.3')
    return artists.join(id3v2Slash ? '/' : ';')
  }
  return firstText(common.artist, common.albumArtist)
}

/**
 * The fields the library stores for audio, from music-metadata's result.
 * Returns null when the file gives no usable duration, so the caller can fall back to ffprobe.
 */
export function toAudioMetadataResult(metadata: IAudioMetadata): AudioMetadataResult | null {
  const {format, common} = metadata
  if (!isUsableDuration(format.duration)) return null
  return {
    duration: Math.floor(format.duration),
    bitrate: format.bitrate ? Math.round(format.bitrate) : undefined,
    // Named as FFmpeg does, so these rows match rows imported with ffprobe in the library and its filters.
    codec: format.audioCodec?.name,
    title: firstText(common.title),
    artist: artistCredit(metadata),
    album: firstText(common.album),
  }
}

/** Duration, bitrate, codec and title/artist/album of a local audio file, read in-process. */
export async function readAudioFileMetadata(pathToFile: string): Promise<AudioMetadataResult | null> {
  const {parseFile} = await loadMusicMetadata()
  const metadata = await parseFile(pathToFile, {duration: true, skipCovers: true})
  return toAudioMetadataResult(metadata)
}

/** The embedded cover of a local audio file (front cover preferred), or null when it has none. */
export async function readEmbeddedAudioCover(pathToFile: string): Promise<IPicture | null> {
  const {parseFile, selectCover} = await loadMusicMetadata()
  const {common} = await parseFile(pathToFile, {skipPostHeaders: true})
  const cover = selectCover(common.picture)
  return cover && cover.data.length > 0 ? cover : null
}
