/**
 * Demo build service worker (MEDIA_CHIPS_DEMO=1): answers `/api/get-file?url=<library path>` and the
 * video stream `/api/video/<id>` with the copies the recorder saved under /demo/files/ (keys: the library
 * path, `video:<id>`). Every other request goes to the network.
 * Plain JS on purpose: it is copied to the site root as is, without bundling.
 */

const FILES_MANIFEST_URL = '/demo/files.json'
let manifestPromise = null

function loadManifest() {
  if (!manifestPromise) {
    manifestPromise = fetch(FILES_MANIFEST_URL, {cache: 'no-cache'})
      .then((response) => (response.ok ? response.json() : {}))
      .catch(() => ({}))
  }
  return manifestPromise
}

self.addEventListener('install', (event) => {
  event.waitUntil(loadManifest().then(() => self.skipWaiting()))
})

self.addEventListener('activate', (event) => {
  event.waitUntil(self.clients.claim())
})

async function serveRecordedFile(request, key) {
  const manifest = await loadManifest()
  const file = manifest[key]
  if (!file) return new Response(null, {status: 404})
  const headers = {}
  const range = request.headers.get('range')
  // Video seeking needs byte ranges; the static host answers them for the real file.
  if (range) headers.range = range
  return fetch(new Request(new URL(file, self.location.origin).href, {headers}))
}

function recordedFileKey(url) {
  if (/^\/api\/get-file\/?$/i.test(url.pathname)) return url.searchParams.get('url')
  const video = /^\/api\/video\/(\d+)\/?$/i.exec(url.pathname)
  return video ? `video:${video[1]}` : null
}

self.addEventListener('fetch', (event) => {
  const key = recordedFileKey(new URL(event.request.url))
  if (key) event.respondWith(serveRecordedFile(event.request, key))
})
