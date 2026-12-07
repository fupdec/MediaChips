import type {NasTransport} from './transport'

type IdleEntry = {transport: NasTransport; fingerprint: string; timer: ReturnType<typeof setTimeout>}
type Owned = {life: AbortController; id: string; fingerprint: string; generation: number}

/**
 * Keeps idle SFTP and WebDAV connections per NAS connection id. An SSH handshake costs 0.25 s to seconds and NAS
 * boxes cap concurrent SSH sessions; a WebDAV connect checks the root folder with a request of its own (a few
 * hundred ms over the internet). Playback, browsing and background processing share one pool.
 * `fingerprint` (config + credential ref) keeps a connection from being reused after the settings changed;
 * `invalidate` drops idle connections and refuses the ones still in use when they come back.
 */
export function createNasConnectionPool(options: {idleMs?: number; maxIdle?: number} = {}) {
  const idleMs = options.idleMs ?? 60_000
  const maxIdle = options.maxIdle ?? 4
  const idle = new Map<string, IdleEntry[]>()
  const owned = new WeakMap<NasTransport, Owned>()
  const generations = new Map<string, number>()
  const generation = (id: string) => generations.get(id) ?? 0

  const close = (transport: NasTransport) => { owned.get(transport)?.life.abort(); transport.close() }
  const remove = (id: string, transport: NasTransport) => {
    const list = idle.get(id)
    const index = list?.findIndex(entry => entry.transport === transport) ?? -1
    if (!list || index < 0) return
    clearTimeout(list[index].timer)
    list.splice(index, 1)
    if (!list.length) idle.delete(id)
  }

  return {
    /** `requestSignal` cancels a handshake that is still pending; once opened, the connection outlives the request. */
    async open(id: string, fingerprint: string, connect: (signal: AbortSignal) => Promise<NasTransport>, requestSignal?: AbortSignal) {
      const life = new AbortController()
      const born = generation(id)
      const cancel = () => life.abort(requestSignal?.reason)
      requestSignal?.addEventListener('abort', cancel, {once: true})
      if (requestSignal?.aborted) cancel()
      try {
        const transport = await connect(life.signal)
        owned.set(transport, {life, id, fingerprint, generation: born})
        return transport
      } finally { requestSignal?.removeEventListener('abort', cancel) }
    },
    /** Latest idle connection that is still open and was made for the same settings. */
    take(id: string, fingerprint: string) {
      const list = idle.get(id)
      while (list?.length) {
        const entry = list.pop()!
        clearTimeout(entry.timer)
        if (entry.fingerprint === fingerprint && entry.transport.isOpen?.() !== false) {
          if (!list.length) idle.delete(id)
          return entry.transport
        }
        close(entry.transport)
      }
      idle.delete(id)
      return undefined
    },
    /** Hand a connection back: reusable ones go idle, the rest are closed. */
    release(transport: NasTransport, reusable: boolean) {
      const info = owned.get(transport)
      if (!info) { transport.close(); return }
      const list = idle.get(info.id) || []
      if (!reusable || info.generation !== generation(info.id) || transport.isOpen?.() === false || list.length >= maxIdle) {
        close(transport); return
      }
      const timer = setTimeout(() => { remove(info.id, transport); close(transport) }, idleMs)
      timer.unref?.()
      list.push({transport, fingerprint: info.fingerprint, timer})
      idle.set(info.id, list)
    },
    owns(transport: NasTransport) { return owned.has(transport) },
    close,
    invalidate(id: string) {
      generations.set(id, generation(id) + 1)
      for (const entry of idle.get(id) || []) { clearTimeout(entry.timer); close(entry.transport) }
      idle.delete(id)
    },
    idleCount(id: string) { return idle.get(id)?.length ?? 0 },
  }
}
export type NasConnectionPool = ReturnType<typeof createNasConnectionPool>

/** One pool per API process. */
export const sharedNasConnectionPool = createNasConnectionPool()

/**
 * Protocols whose connections are pooled. FTP is not: its control connection allows one transfer at a time and
 * servers drop idle sessions quickly.
 */
export const isPooledNasProtocol = (protocol: string) => protocol === 'sftp' || protocol === 'webdav'

export const nasPoolFingerprint = (config: string, credentialRef: string) => `${credentialRef}\u0000${config}`
