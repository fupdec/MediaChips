// Serves the page and the chosen videos from one loopback origin, like the app does.
// WebGL may only read same-origin (or CORS-approved) video, so file:// is not representative.
const fs = require('fs')
const http = require('http')
const path = require('path')
const {pipeline} = require('stream')

const PAGE_FILES = {
  '/': ['index.html', 'text/html; charset=utf-8'],
  '/player.mjs': ['player.mjs', 'text/javascript; charset=utf-8'],
  '/projection.mjs': ['projection.mjs', 'text/javascript; charset=utf-8'],
  '/metrics.mjs': ['metrics.mjs', 'text/javascript; charset=utf-8'],
}
const VIDEO_TYPES = {'.webm': 'video/webm', '.mkv': 'video/x-matroska', '.mov': 'video/quicktime'}

/** {start, end} for one byte range, null without a range, false when it cannot be satisfied. */
function parseRange(header, size) {
  const match = /^bytes=(\d*)-(\d*)$/.exec(header || '')
  if (!match || (!match[1] && !match[2])) return null
  const start = match[1] ? Number(match[1]) : Math.max(0, size - Number(match[2]))
  const end = match[1] && match[2] ? Math.min(Number(match[2]), size - 1) : size - 1
  return start <= end && start < size ? {start, end} : false
}

function sendFile(req, res, file, type) {
  let size
  try { size = fs.statSync(file).size } catch { res.writeHead(404).end(); return }
  const range = parseRange(req.headers.range, size)
  if (range === false) { res.writeHead(416, {'Content-Range': `bytes */${size}`}).end(); return }
  const {start, end} = range || {start: 0, end: size - 1}
  res.writeHead(range ? 206 : 200, {
    'Content-Type': type,
    'Content-Length': Math.max(0, end - start + 1),
    'Accept-Ranges': 'bytes',
    'Cache-Control': 'no-store',
    ...(range ? {'Content-Range': `bytes ${start}-${end}/${size}`} : {}),
  })
  if (req.method === 'HEAD' || size === 0) { res.end(); return }
  // Seeking aborts requests all the time; pipeline closes the file then.
  pipeline(fs.createReadStream(file, {start, end}), res, () => {})
}

function createSpikeServer(files, getInfo) {
  const server = http.createServer((req, res) => {
    // Another site must not reach the videos through a rebound host name.
    if (req.headers.host !== `127.0.0.1:${server.address().port}`) { res.writeHead(403).end(); return }
    const {pathname} = new URL(req.url, 'http://127.0.0.1')
    const page = PAGE_FILES[pathname]
    if (page) return sendFile(req, res, path.join(__dirname, page[0]), page[1])
    if (pathname === '/info') {
      res.writeHead(200, {'Content-Type': 'application/json'})
      res.end(JSON.stringify({files: files.map(file => path.basename(file)), ...getInfo()}))
      return
    }
    const video = /^\/video\/(\d+)$/.exec(pathname)
    const file = video && files[Number(video[1])]
    if (!file) { res.writeHead(404).end(); return }
    sendFile(req, res, file, VIDEO_TYPES[path.extname(file).toLowerCase()] || 'video/mp4')
  })
  return server
}

module.exports = {createSpikeServer, parseRange}
