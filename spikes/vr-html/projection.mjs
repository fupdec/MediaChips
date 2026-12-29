// Pure view math for the VR prototype. The camera looks along -Z, +X is right, +Y is up.
const RAD = Math.PI / 180

export const FOV_MIN = 30
export const FOV_MAX = 110

export const clamp = (value, min, max) => Math.min(max, Math.max(min, value))

/** Column-major 3x3 matrix (WebGL order). Positive yaw looks right, positive pitch looks up. Degrees. */
export function viewMatrix(yaw, pitch) {
  const cy = Math.cos(yaw * RAD), sy = Math.sin(yaw * RAD)
  const cp = Math.cos(pitch * RAD), sp = Math.sin(pitch * RAD)
  return [
    cy, 0, sy,
    -sy * sp, cp, cy * sp,
    -sy * cp, -sp, cy * cp,
  ]
}

/** View after dragging by dx/dy CSS pixels: the picture follows the pointer. */
export function dragView(view, dx, dy, height, coverage) {
  const degreesPerPixel = view.fov / Math.max(1, height)
  const yaw = view.yaw - dx * degreesPerPixel
  return {
    ...view,
    // A 180° video has nothing behind the viewer; a 360° one turns endlessly.
    yaw: coverage === 180 ? clamp(yaw, -90, 90) : ((yaw + 180) % 360 + 360) % 360 - 180,
    pitch: clamp(view.pitch + dy * degreesPerPixel, -90, 90),
  }
}

/** Part of the frame that holds one eye: [x, y, width, height], 0..1 from the top left. */
export function eyeRect(layout, eye) {
  if (layout === 'sbs') return [eye ? 0.5 : 0, 0, 0.5, 1]
  if (layout === 'tb') return [0, eye ? 0.5 : 0, 1, 0.5]
  return [0, 0, 1, 1]
}

/** JS twin of the shader's direction -> texture lookup, for tests. Null means outside the picture. */
export function directionToUv([x, y, z], coverage, rect) {
  const u = Math.atan2(x, -z) / (coverage * RAD) + 0.5
  const v = 0.5 - Math.asin(clamp(y, -1, 1)) / Math.PI
  if (u < 0 || u > 1) return null
  return [rect[0] + u * rect[2], rect[1] + v * rect[3]]
}

export const VERTEX_SHADER = `#version 300 es
out vec2 ndc;
void main() {
  vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  ndc = p * 2.0 - 1.0;
  gl_Position = vec4(ndc, 0, 1);
}`

export const FRAGMENT_SHADER = `#version 300 es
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
