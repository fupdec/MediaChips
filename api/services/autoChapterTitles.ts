import type {ApiDb} from '../types/db'
import {formatChapterClock} from './autoChapterDetect'
import {hasDownloadedModel, labelFramesAtTimestamps} from './videoClipTagger'

function positionalLabel(index: number, total: number): string {
  if (total <= 1) return 'Chapter 1'
  if (index === 0) return 'Opening'
  if (index === total - 1) return 'Ending'
  // Avoid Early/Mid/Late spam when many chapters land in one third of the file.
  return `Chapter ${index + 1}`
}

/**
 * Readable titles without vision labels: positional cue + clock.
 * Example: "Opening · 0:00" — never the filename.
 */
export function buildHeuristicChapterTitles(input: {
  filePathOrName?: string | null
  times: number[]
}): string[] {
  void input.filePathOrName
  const times = (input.times || []).map((t) => Number(t)).filter((t) => Number.isFinite(t) && t >= 0)
  return times.map((time, index) => (
    `${positionalLabel(index, times.length)} · ${formatChapterClock(time)}`
  ))
}

/** Build chapter titles from CLIP labels at each cut (description · clock). */
export function buildTitlesFromVisionLabels(input: {
  times: number[]
  labels: Array<{label: string; score: number} | null>
}): string[] | null {
  const times = (input.times || []).map((t) => Number(t)).filter((t) => Number.isFinite(t) && t >= 0)
  if (!times.length || input.labels.length !== times.length) return null
  if (!input.labels.some((row) => row?.label)) return null

  return times.map((time, index) => {
    const label = String(input.labels[index]?.label || '').trim()
    if (label) return `${label} · ${formatChapterClock(time)}`
    return `${positionalLabel(index, times.length)} · ${formatChapterClock(time)}`
  })
}

export async function buildClipChapterTitles(
  db: ApiDb,
  input: {
    videoPath?: string | null
    times: number[]
    locale?: string
    shouldStop?: () => boolean
    onProgress?: (fraction: number) => void
  },
): Promise<string[] | null> {
  const videoPath = String(input.videoPath || '').trim()
  const times = input.times || []
  if (!videoPath || times.length < 2) return null
  if (!hasDownloadedModel(db)) return null

  const labels = await labelFramesAtTimestamps(db, videoPath, times, {
    locale: input.locale,
    shouldStop: input.shouldStop,
    onProgress: input.onProgress,
  })
  if (!labels) return null
  return buildTitlesFromVisionLabels({times, labels})
}

export async function resolveAutoChapterTitles(
  db: ApiDb,
  input: {
    filePathOrName?: string | null
    /** Resolved on-disk path for frame sampling (CLIP descriptions). */
    videoPath?: string | null
    times: number[]
    locale?: string
    shouldStop?: () => boolean
    onProgress?: (fraction: number) => void
  },
): Promise<string[]> {
  const heuristic = buildHeuristicChapterTitles(input)
  const report = (fraction: number) => input.onProgress?.(Math.min(1, Math.max(0, fraction)))

  let clipTitles: string[] | null = null

  try {
    report(0.05)
    clipTitles = await buildClipChapterTitles(db, {
      videoPath: input.videoPath,
      times: input.times,
      locale: input.locale,
      shouldStop: input.shouldStop,
      onProgress: (fraction) => report(0.05 + fraction * 0.9),
    })
  } catch {
    clipTitles = null
  }

  if (clipTitles?.length === input.times.length) {
    report(1)
    return clipTitles
  }

  report(1)
  return heuristic
}
