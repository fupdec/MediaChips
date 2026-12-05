/**
 * Playback and browsing are interactive; preview extraction, fingerprinting and copy discovery are not.
 * They all talk to the same NAS, whose link and SFTP session limit are shared, so a backlog of background reads
 * makes a stream stall for minutes. Background workers ask this gate before each unit of work and hold off
 * while a stream is open (and shortly after, since players issue a burst of Range requests per seek).
 */
export const NAS_FOREGROUND_GRACE_MS = 8_000
const POLL_MS = 500
/** A background task never waits longer than this for a stream that never ends (a paused player keeps a request open). */
export const NAS_BACKGROUND_MAX_WAIT_MS = 5 * 60_000

/** Upper bound of one scroll hold, so a stuck client cannot freeze background work for long. */
export const NAS_INTERACTION_HOLD_MAX_MS = 5_000

let active = 0
let lastActivityAt = 0
let holdUntil = 0
let clock: () => number = Date.now

/** Marks one interactive NAS read as running. Call the returned function when it ends. */
export function beginNasForegroundWork(): () => void {
  active += 1
  lastActivityAt = clock()
  let ended = false
  return () => {
    if (ended) return
    ended = true
    active = Math.max(0, active - 1)
    lastActivityAt = clock()
  }
}

/**
 * The user is scrolling a library page: probes started now would compete with the thumbnails and list requests
 * of the cards scrolling into view. Unlike a stream, a scroll has no end event, so the UI repeats this while it
 * scrolls and the hold simply runs out. It has no grace period of its own: work resumes right after the hold.
 */
export function holdNasBackgroundWork(ms: number): void {
  const bounded = Math.min(NAS_INTERACTION_HOLD_MAX_MS, Math.max(0, Number(ms) || 0))
  holdUntil = Math.max(holdUntil, clock() + bounded)
}

export function isNasForegroundBusy(): boolean {
  return active > 0 || clock() - lastActivityAt < NAS_FOREGROUND_GRACE_MS || clock() < holdUntil
}

/** Resolves once no interactive NAS read is running, so background work can proceed. Rejects when aborted. */
export async function waitForNasForegroundIdle(signal?: AbortSignal, maxWaitMs = NAS_BACKGROUND_MAX_WAIT_MS): Promise<void> {
  const deadline = clock() + maxWaitMs
  while (isNasForegroundBusy() && clock() < deadline) {
    signal?.throwIfAborted()
    await new Promise<void>(resolve => setTimeout(resolve, POLL_MS).unref())
  }
  signal?.throwIfAborted()
}

/**
 * The gate is not NAS-specific: any work the user is waiting on (a duplicate search over thousands of cards, a player
 * stream) should push background probing and previews out of the way. These names are for callers outside NAS code.
 */
export const beginForegroundWork = beginNasForegroundWork
export const isForegroundBusy = isNasForegroundBusy
export const waitForForegroundIdle = waitForNasForegroundIdle

export function setNasForegroundClockForTests(next: (() => number) | null): void {
  clock = next ?? Date.now
}

export function resetNasForegroundForTests(): void {
  active = 0
  lastActivityAt = 0
  holdUntil = 0
  clock = Date.now
}
