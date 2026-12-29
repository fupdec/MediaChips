import assert from 'node:assert/strict'
import fs from 'node:fs'
import http from 'node:http'
import os from 'node:os'
import path from 'node:path'
import {test} from 'node:test'
import {directionToUv, dragView, eyeRect, viewMatrix} from './projection.mjs'
import {summarize} from './metrics.mjs'
import server from './server.js'

const {createSpikeServer, parseRange} = server
const near = (actual, expected) => actual.forEach((value, i) => assert.ok(Math.abs(value - expected[i]) < 1e-9, `${actual} != ${expected}`))
const forward = (yaw, pitch) => viewMatrix(yaw, pitch).slice(6).map(value => -value)
const mono = eyeRect('mono', 0)

test('the centre of the view lands on the matching point of the frame', () => {
  near(directionToUv(forward(0, 0), 180, mono), [0.5, 0.5])
  near(directionToUv(forward(45, 0), 180, mono), [0.75, 0.5])
  near(directionToUv(forward(90, 0), 360, mono), [0.75, 0.5])
  near(directionToUv(forward(0, 45), 180, mono), [0.5, 0.25])
  near(directionToUv(forward(30, 45), 180, mono), [0.5 + 30 / 180, 0.25])
})

test('nothing is shown behind a 180 degree video', () => {
  assert.equal(directionToUv(forward(120, 0), 180, mono), null)
  assert.ok(directionToUv(forward(120, 0), 360, mono))
})

test('each eye reads its own half', () => {
  near(directionToUv(forward(0, 0), 180, eyeRect('sbs', 0)), [0.25, 0.5])
  near(directionToUv(forward(0, 0), 180, eyeRect('sbs', 1)), [0.75, 0.5])
  near(directionToUv(forward(0, 0), 360, eyeRect('tb', 1)), [0.5, 0.75])
})

test('the picture follows the pointer and stays within limits', () => {
  const view = {yaw: 0, pitch: 0, fov: 80}
  const moved = dragView(view, 100, 50, 800, 180)
  near([moved.yaw, moved.pitch], [-10, 5])
  assert.equal(dragView(view, -5000, 5000, 800, 180).yaw, 90)
  assert.equal(dragView(view, -5000, 5000, 800, 180).pitch, 90)
  near([dragView({...view, yaw: 175}, -100, 0, 800, 360).yaw], [-175])
})

test('statistics separate decoder drops, frames missed by the page and loops', () => {
  const quality = {before: {droppedVideoFrames: 1, totalVideoFrames: 10}, after: {droppedVideoFrames: 3, totalVideoFrames: 20}}
  const frame = (index, mediaTime) => ({presentedFrames: index, mediaTime, displayTime: index * 20})
  const result = summarize({
    // Frame 3 never reached the page; after frame 5 the clip starts over.
    frames: [frame(1, 1), frame(2, 1.02), frame(4, 1.06), frame(5, 1.08), frame(6, 0)],
    wallMs: 100, quality, uploadMs: [1, 3],
  })
  assert.equal(result.sourceFps, 50)
  assert.equal(result.decoderDropped, 2)
  assert.equal(result.missedByPage, 1)
  assert.equal(result.longGaps, 1)
  assert.equal(result.playbackSpeed, 0.8)
  assert.deepEqual(result.uploadMs, {mean: 2, p95: 3})
  assert.equal(result.gpuMs, null)
})

test('byte ranges', () => {
  assert.equal(parseRange(undefined, 10), null)
  assert.deepEqual(parseRange('bytes=2-', 10), {start: 2, end: 9})
  assert.deepEqual(parseRange('bytes=2-50', 10), {start: 2, end: 9})
  assert.deepEqual(parseRange('bytes=-3', 10), {start: 7, end: 9})
  assert.equal(parseRange('bytes=10-', 10), false)
})

test('the server returns ranges of the chosen files only, under its own host', async t => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vr-spike-'))
  const file = path.join(dir, 'clip.mp4')
  fs.writeFileSync(file, '0123456789')
  const instance = createSpikeServer([file], () => ({chrome: 'x'}))
  await new Promise(resolve => instance.listen(0, '127.0.0.1', resolve))
  t.after(() => { instance.close(); fs.rmSync(dir, {recursive: true}) })
  const {port} = instance.address()
  const get = (url, headers = {}) => new Promise((resolve, reject) => {
    http.get({host: '127.0.0.1', port, path: url, headers, agent: false}, res => {
      let body = ''
      res.on('data', chunk => { body += chunk })
      res.on('end', () => resolve({status: res.statusCode, body, headers: res.headers}))
    }).on('error', reject)
  })
  const part = await get('/video/0', {Range: 'bytes=2-4'})
  assert.deepEqual([part.status, part.body, part.headers['content-range']], [206, '234', 'bytes 2-4/10'])
  assert.deepEqual(JSON.parse((await get('/info')).body), {files: ['clip.mp4'], chrome: 'x'})
  for (const page of ['/', '/player.mjs', '/projection.mjs', '/metrics.mjs']) assert.equal((await get(page)).status, 200)
  assert.equal((await get('/video/1')).status, 404)
  assert.equal((await get('/server.js')).status, 404)
  assert.equal((await get('/info', {Host: 'evil.example'})).status, 403)
})
