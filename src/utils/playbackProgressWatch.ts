export interface PlaybackSample {
  currentTime: number
  paused: boolean
  seeking: boolean
  src: string
}

/** Below this step a position change can be a rounding wobble, not real playback. */
const MIN_ADVANCE_SEC = 0.1

/**
 * Tells when playback really moves on after a stall. The element does not always fire
 * 'playing' / 'canplay' once it resumes (seek into a slow stream, mpv cache refills),
 * which left the buffering overlay on screen over a running video.
 */
export function createPlaybackProgressWatch() {
  let baseTime: number | null = null
  let baseSrc = ''

  return {
    /** Forget the baseline: a seek or a new source makes the next position jump meaningless. */
    reset() {
      baseTime = null
    },
    /** Returns true when the position advanced since the last sample during normal playback. */
    sample(state: PlaybackSample): boolean {
      const time = Number(state.currentTime)
      if (state.paused || state.seeking || !Number.isFinite(time) || state.src !== baseSrc) {
        baseSrc = state.src
        baseTime = state.paused || state.seeking || !Number.isFinite(time) ? null : time
        return false
      }
      if (baseTime == null || time < baseTime) {
        baseTime = time
        return false
      }
      if (time - baseTime < MIN_ADVANCE_SEC) return false
      baseTime = time
      return true
    },
  }
}
