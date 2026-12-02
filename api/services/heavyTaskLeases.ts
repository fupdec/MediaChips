import {randomUUID} from 'node:crypto'
import {
  HEAVY_TASK_LEASE_TTL_MS,
  heavyTasksConflict,
  type HeavyTaskKind,
} from '../../shared/heavyTaskConflict'

/**
 * Server-side registry of heavy user-started operations, shared by every client of this server
 * (Electron window, browser tabs, phones over LAN). Each client already blocks conflicts among its
 * own tasks, so a lease only blocks leases of *other* clients; a client's own nested requests
 * (the library health fix calling the preview stream) never trip over its own lease.
 *
 * Leases come in two shapes: held by a client across many requests (renewed, expire after a TTL
 * when the tab dies), and held by one long request for as long as it runs (no TTL).
 */
interface Lease {
  token: string
  kind: HeavyTaskKind
  /** Null for callers that do not identify themselves: they never match anyone, so they always conflict. */
  clientId: string | null
  /** Null while a request holds the lease; it is released when the response closes. */
  expiresAt: number | null
}

export type HeavyLeaseResult =
  | {ok: true; token: string}
  | {ok: false; blockedBy: HeavyTaskKind}

const leases = new Map<string, Lease>()
let clock: () => number = Date.now

function prune(now = clock()) {
  for (const [token, lease] of leases) {
    if (lease.expiresAt !== null && lease.expiresAt <= now) leases.delete(token)
  }
}

function sameClient(lease: Lease, clientId: string | null): boolean {
  return clientId !== null && lease.clientId === clientId
}

/** The running kind of another client that blocks `kind`, or null. */
export function findHeavyLeaseConflict(kind: HeavyTaskKind, clientId: string | null): HeavyTaskKind | null {
  prune()
  for (const lease of leases.values()) {
    if (sameClient(lease, clientId)) continue
    if (heavyTasksConflict(lease.kind, kind)) return lease.kind
  }
  return null
}

export function acquireHeavyLease(input: {
  kind: HeavyTaskKind
  clientId: string | null
  /** Omit for a lease held by a running request. */
  ttlMs?: number
}): HeavyLeaseResult {
  const blockedBy = findHeavyLeaseConflict(input.kind, input.clientId)
  if (blockedBy) return {ok: false, blockedBy}
  const token = randomUUID()
  leases.set(token, {
    token,
    kind: input.kind,
    clientId: input.clientId,
    expiresAt: input.ttlMs ? clock() + input.ttlMs : null,
  })
  return {ok: true, token}
}

/** Extends a client lease. False when it is unknown or already expired (the client should stop). */
export function renewHeavyLease(token: string, clientId: string | null, ttlMs = HEAVY_TASK_LEASE_TTL_MS): boolean {
  prune()
  const lease = leases.get(token)
  if (!lease || lease.expiresAt === null || lease.clientId !== clientId) return false
  lease.expiresAt = clock() + ttlMs
  return true
}

/** Releases a lease. Only its own client may release a client lease. */
export function releaseHeavyLease(token: string, clientId?: string | null): void {
  const lease = leases.get(token)
  if (!lease) return
  if (clientId !== undefined && lease.clientId !== clientId) return
  leases.delete(token)
}

/** Kinds that other clients are running now, for disabling start buttons ahead of time. */
export function listOtherClientsHeavyKinds(clientId: string | null): HeavyTaskKind[] {
  prune()
  const kinds = new Set<HeavyTaskKind>()
  for (const lease of leases.values()) {
    if (!sameClient(lease, clientId)) kinds.add(lease.kind)
  }
  return [...kinds]
}

/** Test hooks. */
export function setHeavyLeasesClockForTests(next: (() => number) | null): void {
  clock = next ?? Date.now
}

export function resetHeavyLeasesForTests(): void {
  leases.clear()
  clock = Date.now
}
