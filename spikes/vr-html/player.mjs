import {FOV_MAX, FOV_MIN, FRAGMENT_SHADER, VERTEX_SHADER, clamp, dragView, eyeRect, viewMatrix} from './projection.mjs'
import {summarize} from './metrics.mjs'

const MEASURE_MS = 15_000
const WARMUP_MS = 1500
const HOME = {yaw: 0, pitch: 0, fov: 80}

const el = Object.fromEntries([...document.querySelectorAll('[id]')].map(node => [node.id, node]))
const {video, canvas} = el
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))

let view = {...HOME}
let eye = 0
let dirty = true
let frameReady = false
let message = ''
let loggedMessage = ''
let report = null
let recording = null
let measuring = false

const gl = canvas.getContext('webgl2', {alpha: false, antialias: false, depth: false, powerPreference: 'high-performance'})
const renderer = gl && createRenderer()
const timer = gl?.getExtension('EXT_disjoint_timer_query_webgl2')
const pendingQueries = []

function createRenderer() {
  const program = gl.createProgram()
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX_SHADER], [gl.FRAGMENT_SHADER, FRAGMENT_SHADER]]) {
    const shader = gl.createShader(type)
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader))
    gl.attachShader(program, shader)
  }
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program))
  gl.useProgram(program)
  gl.bindVertexArray(gl.createVertexArray())
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())
  for (const [name, value] of [
    [gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR],
    [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE],
  ]) gl.texParameteri(gl.TEXTURE_2D, name, value)
  return Object.fromEntries(['view', 'tangent', 'coverage', 'eye', 'texel'].map(name => [name, gl.getUniformLocation(program, name)]))
}

function projection() {
  if (el.mode.value === 'plain') return null
  const [coverage, layout] = el.mode.value.split('-')
  return {coverage: Number(coverage), layout}
}

function draw() {
  const mode = projection()
  if (!renderer || !mode || !frameReady) return
  const width = Math.round(canvas.clientWidth * devicePixelRatio)
  const height = Math.round(canvas.clientHeight * devicePixelRatio)
  if (canvas.width !== width || canvas.height !== height) Object.assign(canvas, {width, height})
  const tangent = Math.tan(view.fov * Math.PI / 360)
  gl.viewport(0, 0, width, height)
  gl.uniformMatrix3fv(renderer.view, false, viewMatrix(view.yaw, view.pitch))
  gl.uniform2f(renderer.tangent, tangent * width / Math.max(1, height), tangent)
  gl.uniform1f(renderer.coverage, mode.coverage * Math.PI / 180)
  gl.uniform4fv(renderer.eye, eyeRect(mode.layout, eye))
  gl.uniform2f(renderer.texel, 1 / video.videoWidth, 1 / video.videoHeight)
  gl.drawArrays(gl.TRIANGLES, 0, 3)
}

function uploadFrame() {
  const started = performance.now()
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, video)
  frameReady = true
  recording?.uploadMs.push(performance.now() - started)
}

function collectQueries() {
  if (!timer) return
  // A disjoint event (GPU clock change) makes every pending result meaningless.
  const disjoint = gl.getParameter(timer.GPU_DISJOINT_EXT)
  while (pendingQueries.length) {
    const {query, target} = pendingQueries[0]
    if (!disjoint && !gl.getQueryParameter(query, gl.QUERY_RESULT_AVAILABLE)) break
    if (!disjoint) target.gpuMs.push(gl.getQueryParameter(query, gl.QUERY_RESULT) / 1e6)
    gl.deleteQuery(query)
    pendingQueries.shift()
  }
}

function onVideoFrame(_now, metadata) {
  video.requestVideoFrameCallback(onVideoFrame)
  recording?.frames.push({
    mediaTime: metadata.mediaTime,
    presentedFrames: metadata.presentedFrames,
    displayTime: metadata.expectedDisplayTime,
  })
  if (!renderer || !projection()) return
  const query = recording && timer ? gl.createQuery() : null
  if (query) gl.beginQuery(timer.TIME_ELAPSED_EXT, query)
  try {
    uploadFrame()
    draw()
    dirty = false
  } catch (error) {
    message = `WebGL cannot read this video: ${error.message}`
  }
  if (query) {
    gl.endQuery(timer.TIME_ELAPSED_EXT)
    pendingQueries.push({query, target: recording})
  }
}

function onAnimationFrame(now) {
  requestAnimationFrame(onAnimationFrame)
  if (recording?.turn) {
    // Keep turning during the measurement: that is the load of a user looking around.
    view = {...view, yaw: 45 * Math.sin((now - recording.startedAt) / 1500)}
    dirty = true
  }
  if (dirty) {
    draw()
    dirty = false
  }
  collectQueries()
}

async function measureMode(mode, start) {
  el.mode.value = mode
  applyMode()
  video.currentTime = start
  await video.play()
  await sleep(WARMUP_MS)
  const before = video.getVideoPlaybackQuality()
  const current = {frames: [], uploadMs: [], gpuMs: [], startedAt: performance.now(), turn: mode !== 'plain'}
  recording = current
  await sleep(MEASURE_MS)
  recording = null
  const wallMs = performance.now() - current.startedAt
  const after = video.getVideoPlaybackQuality()
  await sleep(200) // the last GPU timings arrive a few frames later
  return summarize({...current, wallMs, quality: {before, after}})
}

async function measure() {
  const saved = {mode: el.mode.value, view, time: video.currentTime}
  const vrMode = saved.mode === 'plain' ? '180-sbs' : saved.mode
  const start = Math.max(0, Math.min(video.currentTime, video.duration - (MEASURE_MS + WARMUP_MS) / 1000 - 1))
  measuring = true
  report = null
  updateControls()
  try {
    message = 'Measuring plain video…'
    const plain = await measureMode('plain', start)
    message = 'Measuring WebGL…'
    const webgl = await measureMode(vrMode, start)
    report = {
      file: el.file.selectedOptions[0]?.textContent,
      video: `${video.videoWidth}x${video.videoHeight}`,
      canvas: `${canvas.width}x${canvas.height}`,
      mode: vrMode,
      gpu: gpuName(),
      ...environment,
      plain,
      webgl,
    }
    message = ''
    console.log(`[vr-html] report\n${JSON.stringify(report, null, 2)}`)
  } catch (error) {
    message = `Measurement failed: ${error.message}`
  } finally {
    recording = null
    measuring = false
    video.pause()
    el.mode.value = saved.mode
    view = saved.view
    video.currentTime = saved.time
    applyMode()
    updateControls()
  }
}

function gpuName() {
  const debug = gl?.getExtension('WEBGL_debug_renderer_info')
  return debug ? gl.getParameter(debug.UNMASKED_RENDERER_WEBGL) : null
}

function applyMode() {
  canvas.hidden = !projection()
  if (projection()?.coverage === 180) view = {...view, yaw: clamp(view.yaw, -90, 90)}
  // The texture is stale after plain mode, and a paused video sends no new frame.
  if (!canvas.hidden && renderer && video.readyState >= 2) {
    try { uploadFrame() } catch (error) { message = `WebGL cannot read this video: ${error.message}` }
  }
  dirty = true
}

function updateControls() {
  for (const id of ['play', 'seek', 'file', 'mode', 'eye', 'reset', 'measure']) el[id].disabled = measuring
  el.measure.disabled ||= !renderer || !video.videoWidth
  el.copy.disabled = !report
}

function updateInfo() {
  if (message !== loggedMessage) {
    loggedMessage = message
    if (message) console.log(`[vr-html] ${message}`)
  }
  const quality = video.getVideoPlaybackQuality()
  el.play.textContent = video.paused ? 'Play' : 'Pause'
  if (video.duration && document.activeElement !== el.seek) el.seek.value = video.currentTime / video.duration
  el.info.textContent = [
    `${video.videoWidth}x${video.videoHeight}  dropped ${quality.droppedVideoFrames} / ${quality.totalVideoFrames}`,
    `yaw ${view.yaw.toFixed(0)}°  pitch ${view.pitch.toFixed(0)}°  fov ${view.fov.toFixed(0)}°`,
    message,
    report && JSON.stringify(report, null, 2),
  ].filter(Boolean).join('\n')
}

function openFile(index) {
  message = ''
  report = null
  frameReady = false
  view = {...HOME}
  video.src = `/video/${index}`
  updateControls()
  video.play().catch(() => {}) // the error event explains real failures
}

let drag = null
canvas.addEventListener('pointerdown', event => {
  if (measuring || event.button !== 0) return
  drag = {id: event.pointerId, x: event.clientX, y: event.clientY}
  canvas.setPointerCapture(event.pointerId)
  canvas.classList.add('dragging')
})
canvas.addEventListener('pointermove', event => {
  if (measuring || drag?.id !== event.pointerId) return
  view = dragView(view, event.clientX - drag.x, event.clientY - drag.y, canvas.clientHeight, projection()?.coverage)
  Object.assign(drag, {x: event.clientX, y: event.clientY})
  dirty = true
})
canvas.addEventListener('lostpointercapture', () => {
  drag = null
  canvas.classList.remove('dragging')
})
canvas.addEventListener('wheel', event => {
  event.preventDefault()
  if (measuring) return
  view = {...view, fov: clamp(view.fov + event.deltaY * 0.05, FOV_MIN, FOV_MAX)}
  dirty = true
}, {passive: false})
canvas.addEventListener('webglcontextlost', () => { message = 'WebGL context lost; restart the prototype' })

el.play.onclick = () => video.paused ? video.play().catch(() => {}) : video.pause()
el.mute.onclick = () => {
  video.muted = !video.muted
  el.mute.textContent = video.muted ? 'Unmute' : 'Mute'
}
el.seek.oninput = () => { if (video.duration) video.currentTime = Number(el.seek.value) * video.duration }
el.seek.onchange = () => el.seek.blur()
el.file.onchange = () => openFile(el.file.value)
el.mode.onchange = applyMode
el.eye.onclick = () => {
  eye = eye ? 0 : 1
  el.eye.textContent = eye ? 'Right eye' : 'Left eye'
  dirty = true
}
el.reset.onclick = () => { view = {...HOME}; dirty = true }
el.measure.onclick = measure
el.copy.onclick = () => navigator.clipboard.writeText(JSON.stringify(report, null, 2))
  .then(() => { message = 'Report copied' }, error => { message = `Copy failed: ${error.message}` })

video.addEventListener('error', () => {
  message = `Cannot play this file: ${video.error?.message || `error ${video.error?.code}`}`
  updateControls()
})
video.addEventListener('loadedmetadata', () => {
  const limit = gl?.getParameter(gl.MAX_TEXTURE_SIZE) ?? 0
  if (!video.videoWidth) message = 'No picture: this video codec is not supported here'
  else if (Math.max(video.videoWidth, video.videoHeight) > limit) message = `The frame is larger than the GPU texture limit (${limit})`
  updateControls()
})
new ResizeObserver(() => { dirty = true }).observe(canvas)

if (!renderer) message = 'WebGL 2 is not available'
const {files, ...environment} = await (await fetch('/info')).json()
el.file.append(...files.map((name, index) => new Option(name, String(index))))
video.requestVideoFrameCallback(onVideoFrame)
requestAnimationFrame(onAnimationFrame)
setInterval(updateInfo, 250)
openFile(0)
