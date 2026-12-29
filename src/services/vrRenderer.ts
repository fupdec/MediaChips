import {vrEyeRect, vrFov, vrViewMatrix, type PlayerVrProjection, type PlayerVrView} from '@/utils/playerVr'

const VERTEX_SHADER = `#version 300 es
out vec2 ndc;
void main() {
  vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  ndc = p * 2.0 - 1.0;
  gl_Position = vec4(ndc, 0, 1);
}`

// The direction -> frame lookup has a tested twin: vrDirectionToUv in playerVr.ts.
const FRAGMENT_SHADER = `#version 300 es
precision highp float;
uniform sampler2D frame;
uniform mat3 view;
uniform vec2 tangent;   // half-size of the image plane at distance 1
uniform float coverage; // horizontal angle of the video, radians
uniform vec4 eye;       // x, y, width, height of one eye in the frame
uniform vec2 texel;
in vec2 ndc;
out vec4 color;
const float PI = 3.141592653589793;
void main() {
  vec3 d = normalize(view * vec3(ndc * tangent, -1.0));
  float u = atan(d.x, -d.z) / coverage + 0.5;
  float v = 0.5 - asin(clamp(d.y, -1.0, 1.0)) / PI;
  if (u < 0.0 || u > 1.0) { color = vec4(0, 0, 0, 1); return; }
  // Stay half a texel inside, so filtering never mixes in the other eye.
  vec2 uv = clamp(eye.xy + vec2(u, v) * eye.zw, eye.xy + texel * 0.5, eye.xy + eye.zw - texel * 0.5);
  color = vec4(texture(frame, uv).rgb, 1);
}`

export interface VrRenderer {
  /** Takes the current frame. Throws when the page may not read the video or the GPU cannot hold it. */
  upload(video: HTMLVideoElement): void
  draw(view: PlayerVrView, zoom: number, projection: PlayerVrProjection, size: {width: number; height: number}): void
  dispose(): void
}

/** Projects one eye of an equirectangular video frame onto a flat view. Null without WebGL 2. */
export function createVrRenderer(canvas: HTMLCanvasElement): VrRenderer | null {
  const gl = canvas.getContext('webgl2', {
    alpha: false, antialias: false, depth: false, powerPreference: 'high-performance',
  })
  if (!gl) return null

  const program = gl.createProgram()
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX_SHADER], [gl.FRAGMENT_SHADER, FRAGMENT_SHADER]] as const) {
    const shader = gl.createShader(type)
    if (!shader) return null
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    gl.attachShader(program, shader)
    gl.deleteShader(shader)
  }
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    console.warn('VR shader failed to link', gl.getProgramInfoLog(program))
    return null
  }
  gl.useProgram(program)
  const vertexArray = gl.createVertexArray()
  gl.bindVertexArray(vertexArray)
  const texture = gl.createTexture()
  gl.bindTexture(gl.TEXTURE_2D, texture)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
  const uniform = (name: string) => gl.getUniformLocation(program, name)
  const uniforms = {
    view: uniform('view'), tangent: uniform('tangent'), coverage: uniform('coverage'),
    eye: uniform('eye'), texel: uniform('texel'),
  }
  const maxSide = Number(gl.getParameter(gl.MAX_TEXTURE_SIZE))
  let frame: {width: number; height: number} | null = null

  return {
    upload(video) {
      const width = video.videoWidth, height = video.videoHeight
      if (!width || !height) return
      if (Math.max(width, height) > maxSide) throw new Error(`Video frame exceeds the GPU texture limit (${maxSide})`)
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, video)
      frame = {width, height}
    },
    draw(view, zoom, projection, size) {
      if (!frame || !size.width || !size.height) return
      const ratio = window.devicePixelRatio || 1
      const width = Math.max(1, Math.round(size.width * ratio))
      const height = Math.max(1, Math.round(size.height * ratio))
      if (canvas.width !== width || canvas.height !== height) {
        canvas.width = width
        canvas.height = height
      }
      const tangent = Math.tan(vrFov(zoom) * Math.PI / 360)
      gl.viewport(0, 0, width, height)
      gl.uniformMatrix3fv(uniforms.view, false, vrViewMatrix(view))
      gl.uniform2f(uniforms.tangent, tangent * width / height, tangent)
      gl.uniform1f(uniforms.coverage, projection.coverage * Math.PI / 180)
      gl.uniform4fv(uniforms.eye, vrEyeRect(projection.layout))
      gl.uniform2f(uniforms.texel, 1 / frame.width, 1 / frame.height)
      gl.drawArrays(gl.TRIANGLES, 0, 3)
    },
    dispose() {
      gl.deleteTexture(texture)
      gl.deleteVertexArray(vertexArray)
      gl.deleteProgram(program)
      // An 8K frame is over 100 MB of GPU memory: do not wait for the garbage collector.
      gl.getExtension('WEBGL_lose_context')?.loseContext()
    },
  }
}
