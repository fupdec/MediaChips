// Pure playback statistics for the VR prototype.
const round = value => Math.round(value * 100) / 100

export function percentile(values, share) {
  if (!values.length) return null
  const sorted = [...values].sort((a, b) => a - b)
  return sorted[Math.min(sorted.length - 1, Math.floor(share * sorted.length))]
}

const summary = values => values.length
  ? {mean: round(values.reduce((sum, value) => sum + value, 0) / values.length), p95: round(percentile(values, 0.95))}
  : null

/**
 * frames: one entry per requestVideoFrameCallback, {mediaTime (s), presentedFrames, displayTime (ms)}.
 * quality: getVideoPlaybackQuality() before and after.
 */
export function summarize({frames, wallMs, quality, uploadMs = [], gpuMs = []}) {
  const steps = []
  const intervals = []
  let mediaSeconds = 0
  for (let i = 1; i < frames.length; i++) {
    const step = frames[i].mediaTime - frames[i - 1].mediaTime
    // The clip loops: a jump back is not a frame step.
    if (step > 0) {
      mediaSeconds += step
      if (frames[i].presentedFrames - frames[i - 1].presentedFrames === 1) steps.push(step * 1000)
    }
    intervals.push(frames[i].displayTime - frames[i - 1].displayTime)
  }
  const period = percentile(steps, 0.5)
  const presented = frames.length > 1 ? frames.at(-1).presentedFrames - frames[0].presentedFrames : 0
  return {
    seconds: round(wallMs / 1000),
    sourceFps: period ? round(1000 / period) : null,
    shownFps: round(Math.max(0, frames.length - 1) / (wallMs / 1000)),
    decoderDropped: quality.after.droppedVideoFrames - quality.before.droppedVideoFrames,
    decoderTotal: quality.after.totalVideoFrames - quality.before.totalVideoFrames,
    /** Presented by the browser, but the page was too late to draw them. */
    missedByPage: Math.max(0, presented - (frames.length - 1)),
    longGaps: period ? intervals.filter(interval => interval > period * 1.5).length : null,
    playbackSpeed: round(mediaSeconds / (wallMs / 1000)),
    uploadMs: summary(uploadMs),
    gpuMs: summary(gpuMs),
  }
}
