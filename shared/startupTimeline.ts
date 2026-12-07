/** Shared cold-start clock: Electron, API child and renderer share one t0. */

export const STARTUP_T0_ENV = 'MEDIA_CHIPS_STARTUP_T0'

/** Parse MEDIA_CHIPS_STARTUP_T0 or fall back to `now` so standalone servers still mark phases. */
export function resolveStartupT0(
  env: NodeJS.ProcessEnv | Record<string, string | undefined> = process.env,
  now = Date.now(),
): number {
  const raw = env[STARTUP_T0_ENV]
  const parsed = raw != null && raw !== '' ? Number(raw) : Number.NaN
  return Number.isFinite(parsed) && parsed > 0 ? parsed : now
}

export function formatStartupMark(phase: string, t0: number, now = Date.now()): string {
  return `[startup] ${phase} (+${Math.max(0, now - t0)}ms)`
}

/** Log a phase mark; returns elapsed ms from t0. */
export function logStartupMark(
  phase: string,
  t0: number,
  log: (message: string) => void = console.log,
  now = Date.now(),
): number {
  const elapsedMs = Math.max(0, now - t0)
  log(formatStartupMark(phase, t0, now))
  return elapsedMs
}

/** Match lines produced by formatStartupMark / optional ", wait Nms" suffix. */
export const STARTUP_MARK_RE = /^\[startup\] (.+?) \(\+(\d+)ms(?:, wait (\d+)ms)?\)$/

export function parseStartupMark(line: string): {
  phase: string
  offsetMs: number
  waitMs: number | null
} | null {
  const trimmed = line.trim()
  const match = STARTUP_MARK_RE.exec(trimmed)
  if (!match) return null
  return {
    phase: match[1],
    offsetMs: Number(match[2]),
    waitMs: match[3] != null ? Number(match[3]) : null,
  }
}
