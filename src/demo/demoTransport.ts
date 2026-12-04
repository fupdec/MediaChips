import axios, {AxiosError, AxiosHeaders, type AxiosAdapter, type AxiosResponse, type InternalAxiosRequestConfig} from 'axios'
import {isDemoApiPath, type DemoFixtureIndex, type DemoResolution} from '@/demo/demoFixtures'

/**
 * Demo build only: answers every API call from recorded fixtures, so the UI runs on a static host
 * with no backend. Files (`/api/get-file`, `/api/video/:id`) are served by the demo service worker, because
 * <img>/<video> requests never pass through axios or fetch.
 */

export interface DemoTransportOptions {
  /** A write the demo cannot perform (it has no backend). */
  onBlocked?: (method: string, url: string) => void
  /** A read nobody recorded; logged so gaps in the fixtures are easy to find. */
  onMiss?: (method: string, url: string) => void
}

export const DEMO_READ_ONLY_ERROR = 'demo_read_only'

function pathnameOf(url: string): string {
  try {
    return new URL(url, window.location.href).pathname
  } catch {
    return ''
  }
}

/** Files go through the service worker (demo-sw.js) so ranges and caching behave like a real file server. */
export function isDemoServiceWorkerPath(pathname: string): boolean {
  return /^\/api\/get-file\/?$/i.test(pathname) || /^\/api\/video\/\d+\/?$/i.test(pathname)
}

function fallbackResolution(resolution: DemoResolution): {status: number; data: unknown} {
  if (resolution.kind === 'hit' || resolution.kind === 'accepted') return {status: resolution.status, data: resolution.data}
  if (resolution.kind === 'blocked') return {status: 403, data: {error: DEMO_READ_ONLY_ERROR, demo: true}}
  return {status: 404, data: {error: 'Not available in the demo', demo: true}}
}

function report(resolution: DemoResolution, method: string, url: string, options: DemoTransportOptions) {
  if (resolution.kind === 'blocked') options.onBlocked?.(method, url)
  else if (resolution.kind === 'miss') options.onMiss?.(method, url)
}

export function createDemoAxiosAdapter(index: DemoFixtureIndex | Promise<DemoFixtureIndex>, options: DemoTransportOptions = {}): AxiosAdapter {
  return async (config: InternalAxiosRequestConfig): Promise<AxiosResponse> => {
    const url = axios.getUri(config)
    const method = (config.method || 'get').toUpperCase()
    if (!isDemoApiPath(pathnameOf(url))) {
      throw new AxiosError(`The demo does not reach ${url}`, AxiosError.ERR_NETWORK, config)
    }

    const resolution = (await index).resolve({method, url, body: config.data})
    report(resolution, method, url, options)
    const {status, data} = fallbackResolution(resolution)
    const response: AxiosResponse = {
      data,
      status,
      statusText: status < 400 ? 'OK' : 'Demo',
      headers: new AxiosHeaders({'content-type': 'application/json'}),
      config,
      request: {demo: true},
    }
    const validate = config.validateStatus ?? ((code: number) => code >= 200 && code < 300)
    if (validate(status)) return response
    throw new AxiosError(
      `Request failed with status code ${status}`,
      status >= 500 ? AxiosError.ERR_BAD_RESPONSE : AxiosError.ERR_BAD_REQUEST,
      config,
      response.request,
      response,
    )
  }
}

async function readFetchBody(input: RequestInfo | URL, init?: RequestInit): Promise<unknown> {
  if (init?.body !== undefined && init.body !== null) return typeof init.body === 'string' ? init.body : init.body
  if (input instanceof Request && input.body) return input.clone().text()
  return undefined
}

export function createDemoFetch(
  index: DemoFixtureIndex | Promise<DemoFixtureIndex>,
  realFetch: typeof fetch,
  options: DemoTransportOptions = {},
): typeof fetch {
  return async (input, init) => {
    const url = input instanceof Request ? input.url : String(input)
    const pathname = pathnameOf(url)
    if (!isDemoApiPath(pathname) || isDemoServiceWorkerPath(pathname)) return realFetch(input, init)

    const method = (init?.method || (input instanceof Request ? input.method : 'GET')).toUpperCase()
    const resolution = (await index).resolve({method, url, body: await readFetchBody(input, init)})
    report(resolution, method, url, options)
    const {status, data} = fallbackResolution(resolution)
    const noBody = status === 204 || status === 304 || method === 'HEAD'
    return new Response(noBody ? null : JSON.stringify(data ?? null), {
      status,
      headers: {'content-type': 'application/json'},
    })
  }
}

/**
 * Stands in for server sockets (folder watcher, operations): opens and then stays quiet, so the UI
 * sees a healthy connection without retry loops or reconnect banners.
 */
export class DemoWebSocket extends EventTarget {
  static readonly CONNECTING = 0
  static readonly OPEN = 1
  static readonly CLOSING = 2
  static readonly CLOSED = 3
  readonly CONNECTING = 0
  readonly OPEN = 1
  readonly CLOSING = 2
  readonly CLOSED = 3

  readonly url: string
  readonly protocol = ''
  readonly extensions = ''
  binaryType: BinaryType = 'blob'
  bufferedAmount = 0
  readyState = DemoWebSocket.CONNECTING
  onopen: ((event: Event) => void) | null = null
  onmessage: ((event: MessageEvent) => void) | null = null
  onerror: ((event: Event) => void) | null = null
  onclose: ((event: CloseEvent) => void) | null = null

  constructor(url: string | URL) {
    super()
    this.url = String(url)
    setTimeout(() => {
      if (this.readyState !== DemoWebSocket.CONNECTING) return
      this.readyState = DemoWebSocket.OPEN
      const event = new Event('open')
      this.dispatchEvent(event)
      this.onopen?.(event)
    }, 0)
  }

  send(_data: unknown): void {
    // Nothing listens on the other side.
  }

  close(code = 1000, reason = ''): void {
    if (this.readyState === DemoWebSocket.CLOSED) return
    this.readyState = DemoWebSocket.CLOSED
    const event = new CloseEvent('close', {code, reason, wasClean: true})
    this.dispatchEvent(event)
    this.onclose?.(event)
  }
}

/** Synchronous so it runs before any store or route can call the API; requests wait for `index`. */
export function installDemoTransport(index: DemoFixtureIndex | Promise<DemoFixtureIndex>, options: DemoTransportOptions = {}): void {
  axios.defaults.adapter = createDemoAxiosAdapter(index, options)
  window.fetch = createDemoFetch(index, window.fetch.bind(window), options)
  window.WebSocket = DemoWebSocket as unknown as typeof WebSocket
}
