import {execFile} from 'child_process'
import {promisify} from 'util'
import {getFfmpegPath} from './ffmpegPaths'

const exec = promisify(execFile)
const HDR_TRANSFERS = new Set(['smpte2084', 'arib-std-b67'])
const support = new Map<string, Promise<boolean>>()

/** PQ (HDR10, HDR10+) or HLG, by ffprobe `color_transfer`. */
export function isHdrTransfer(transfer: unknown): transfer is string {
  return typeof transfer === 'string' && HDR_TRANSFERS.has(transfer)
}

/**
 * Converts HDR frames to ordinary BT.709 colours; without it they look grey and washed out.
 * Belongs after the scale filter, because its cost grows with the frame size.
 */
export function buildToneMapFilter(transfer: string): string {
  return [
    // zscale refuses frames with unknown colours, and some files declare only the transfer.
    `setparams=color_primaries=bt2020:color_trc=${transfer}:colorspace=bt2020nc`,
    // zscale rejects odd sizes in subsampled formats, so the chroma is full-size around it.
    'format=yuv444p10le',
    // 203 nits is the HDR reference white; with mobius it keeps faces and midtones at their
    // ordinary level, where the common hable/100 pair makes the picture visibly darker.
    'zscale=t=linear:npl=203',
    'format=gbrpf32le',
    'zscale=p=bt709',
    'tonemap=tonemap=mobius:desat=0',
    'zscale=t=bt709:m=bt709:r=tv',
    'format=yuv444p',
    'format=yuv420p',
  ].join(',')
}

/** A system FFmpeg (FFMPEG_PATH) may be built without zimg; pictures are then made without the conversion. */
function supportsToneMapping(ffmpegPath: string): Promise<boolean> {
  let result = support.get(ffmpegPath)
  if (!result) {
    result = exec(ffmpegPath, ['-hide_banner', '-filters'], {windowsHide: true, timeout: 15_000, maxBuffer: 4 * 1024 * 1024})
      .then(({stdout}) => /\szscale\s/.test(stdout) && /\stonemap\s/.test(stdout))
      .catch(() => {
        support.delete(ffmpegPath)
        return false
      })
    support.set(ffmpegPath, result)
  }
  return result
}

/** Filter for the given `color_transfer`, or null when the video is not HDR or cannot be converted. */
export async function resolveToneMapFilter(transfer: unknown): Promise<string | null> {
  if (!isHdrTransfer(transfer)) return null
  return await supportsToneMapping(getFfmpegPath()) ? buildToneMapFilter(transfer) : null
}
