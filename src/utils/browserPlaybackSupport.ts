import {VIDEO_CONTENT_TYPES} from '@shared/mediaFormats'

/** Probe the audio track separately: a browser may play video while dropping audio. */
export function hasUnsupportedBrowserAudio(
  media: Pick<HTMLMediaElement, 'canPlayType'>,
  codec: string | null | undefined,
): boolean {
  const types: Record<string, string[]> = {
    aac: ['audio/mp4; codecs="mp4a.40.2"'],
    mp3: ['audio/mpeg'],
    opus: ['audio/webm; codecs="opus"', 'audio/ogg; codecs="opus"'],
    vorbis: ['audio/webm; codecs="vorbis"', 'audio/ogg; codecs="vorbis"'],
    flac: ['audio/flac'],
    ac3: ['audio/mp4; codecs="ac-3"'],
    eac3: ['audio/mp4; codecs="ec-3"'],
    dts: ['audio/vnd.dts'],
    truehd: ['audio/true-hd'],
    wmav1: ['audio/x-ms-wma'],
    wmav2: ['audio/x-ms-wma'],
    wmapro: ['audio/x-ms-wma'],
    pcm_s16le: ['audio/wav; codecs="1"'],
    pcm_s24le: ['audio/wav; codecs="1"'],
  }
  const candidates = codec ? types[codec] : undefined
  // Unknown / incomplete probe results must not prevent a native playback attempt.
  return Boolean(candidates?.length && candidates.every(type => !media.canPlayType(type)))
}

/** ffprobe format_name token -> MIME type to ask canPlayType about. */
const CONTAINER_MIME_TYPES: Array<[token: string, mime: string]> = [
  ['mp4', 'video/mp4'],
  ['mov', 'video/mp4'],
  ['matroska', 'video/x-matroska'],
  ['mpegts', 'video/mp2t'],
  ['avi', 'video/x-msvideo'],
  ['flv', 'video/x-flv'],
  ['asf', 'video/x-ms-asf'],
  ['ogg', 'video/ogg'],
  ['mpeg', 'video/mpeg'],
]

/**
 * True only when the browser positively cannot open this container (e.g. MPEG-TS, AVI).
 * Unknown containers return false so a native attempt is never blocked by missing data.
 */
export function hasUnsupportedBrowserContainer(
  media: Pick<HTMLMediaElement, 'canPlayType'>,
  container: string | null | undefined,
): boolean {
  if (!container) return false
  const tokens = container.split(',').map(token => token.trim())
  const match = CONTAINER_MIME_TYPES.find(([token]) => tokens.includes(token))
  return Boolean(match && !media.canPlayType(match[1]))
}

/**
 * Extensions whose container alone rules out playback in Chromium. MP4 relatives, MKV and Ogg are
 * left out: there the codecs decide, so the file has to be probed.
 */
const PROBE_FREE_EXTENSIONS = new Set([
  'avi', 'divx', 'wmv', 'asf', 'flv', 'rm', 'rmvb', 'mxf',
  'mpg', 'mpeg', 'mpe', 'm1v', 'm2v', 'vob', 'mod',
  'ts', 'mts', 'm2ts', 'm2t', 'tod',
])

/**
 * Decides by file name, without reading the file. The browser is still asked, because some
 * (Safari with MPEG-TS) do play these containers; false means "probe the file".
 */
export function hasUnsupportedBrowserExtension(
  media: Pick<HTMLMediaElement, 'canPlayType'>,
  filePath: string | null | undefined,
): boolean {
  const extension = /\.([^./\\]+)$/.exec(filePath || '')?.[1].toLowerCase()
  if (!extension || !PROBE_FREE_EXTENSIONS.has(extension)) return false
  return !media.canPlayType(VIDEO_CONTENT_TYPES[extension])
}

/** Ask the playback browser about known video codecs; incomplete probes stay advisory. */
export function hasUnsupportedBrowserVideo(
  media: Pick<HTMLMediaElement, 'canPlayType'>,
  codec: string | null | undefined,
): boolean {
  const types: Record<string, string[]> = {
    h264: ['video/mp4; codecs="avc1.42E01E"'],
    hevc: ['video/mp4; codecs="hvc1.1.6.L93.B0"', 'video/mp4; codecs="hev1.1.6.L93.B0"'],
    vp8: ['video/webm; codecs="vp8"'],
    vp9: ['video/webm; codecs="vp9"'],
    av1: ['video/mp4; codecs="av01.0.04M.08"'],
    mpeg4: ['video/mp4; codecs="mp4v.20.9"'],
    mpeg2video: ['video/mpeg; codecs="mp2v"'],
    mpeg1video: ['video/mpeg'],
    msmpeg4v2: ['video/x-msvideo'],
    msmpeg4v3: ['video/x-msvideo'],
    wmv1: ['video/x-ms-wmv'],
    wmv2: ['video/x-ms-wmv'],
    wmv3: ['video/x-ms-wmv'],
    vc1: ['video/x-ms-wmv'],
    flv1: ['video/x-flv'],
    vp6f: ['video/x-flv'],
    rv30: ['video/vnd.rn-realvideo'],
    rv40: ['video/vnd.rn-realvideo'],
    prores: ['video/quicktime; codecs="apcn"'],
  }
  const candidates = codec ? types[codec] : undefined
  return Boolean(candidates?.length && candidates.every(type => !media.canPlayType(type)))
}
