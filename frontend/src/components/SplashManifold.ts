const rings = 27
const samples = 192
const tau = 2 * Math.PI

function manifold() {
  const coordinates = new Float32Array(rings * (samples + 1) * 6)
  let offset = 0
  for (let ring = 0; ring < rings; ring++) {
    const v = ring * tau / rings
    const endAngle = ring % 2 ? Math.PI / 6 : -Math.PI / 6
    for (let i = 0; i <= samples; i++) {
      const u = tau * i / samples
      const radius = 2.12 + .69 * Math.cos(3 * u + v) + .13 * Math.sin(5 * u - 2 * v)
      const tx = 14 * Math.cos(u)
      const ty = 6 * Math.sin(u)
      coordinates[offset++] = radius * Math.cos(2 * u)
      coordinates[offset++] = .82 * Math.sin(3 * u + v) + .32 * Math.sin(v)
      coordinates[offset++] = radius * Math.sin(2 * u)
      coordinates[offset++] = tx * Math.cos(endAngle) - ty * Math.sin(endAngle)
      coordinates[offset++] = tx * Math.sin(endAngle) + ty * Math.cos(endAngle)
      coordinates[offset++] = ring % 6 === 0 ? .82 : .16 + .14 * Math.sin(v) ** 2
    }
  }
  return coordinates
}

const vertexSource = `#version 300 es
layout(location = 0) in vec3 sourcePoint;
layout(location = 1) in vec2 targetPoint;
layout(location = 2) in float opacity;
uniform vec2 viewport;
uniform vec2 orbitCenter;
uniform vec2 dockCenter;
uniform vec2 scales;
uniform vec2 angles;
uniform float blend;
out float alpha;
void main() {
  float depth = sourcePoint.x * sin(angles.x) + sourcePoint.z * cos(angles.x);
  float lateral = sourcePoint.x * cos(angles.x) - sourcePoint.z * sin(angles.x);
  vec2 projection = vec2(lateral, sourcePoint.y * cos(angles.y) + depth * sin(angles.y));
  vec2 source = orbitCenter + projection * scales.x * (6.9 / (7.6 + depth * 0.78));
  vec2 target = dockCenter + targetPoint * scales.y;
  vec2 position = 2.0 * mix(source, target, blend) / viewport - 1.0;
  gl_Position = vec4(position.x, -position.y, 0.0, 1.0);
  alpha = opacity;
}`

const fragmentSource = `#version 300 es
precision mediump float;
uniform vec3 ink;
uniform float fade;
in float alpha;
out vec4 color;
void main() { color = vec4(ink, alpha * fade); }`

function compile(gl: WebGL2RenderingContext, kind: number, source: string) {
  const shader = gl.createShader(kind)
  if (!shader) return null
  gl.shaderSource(shader, source)
  gl.compileShader(shader)
  if (gl.getShaderParameter(shader, gl.COMPILE_STATUS)) return shader
  gl.deleteShader(shader)
  return null
}

export function createManifold(canvas: HTMLCanvasElement, paint: string) {
  const gl = canvas.getContext('webgl2', { alpha: true, antialias: true, premultipliedAlpha: true })
  if (!gl) return null
  const vertex = compile(gl, gl.VERTEX_SHADER, vertexSource)
  const fragment = compile(gl, gl.FRAGMENT_SHADER, fragmentSource)
  const program = gl.createProgram()
  const buffer = gl.createBuffer()
  const array = gl.createVertexArray()
  const dispose = () => {
    gl.deleteBuffer(buffer)
    gl.deleteVertexArray(array)
    gl.deleteProgram(program)
    if (vertex) gl.deleteShader(vertex)
    if (fragment) gl.deleteShader(fragment)
  }
  if (!vertex || !fragment || !program || !buffer || !array) {
    dispose()
    return null
  }
  gl.attachShader(program, vertex)
  gl.attachShader(program, fragment)
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    dispose()
    return null
  }
  gl.useProgram(program)
  gl.bindVertexArray(array)
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer)
  gl.bufferData(gl.ARRAY_BUFFER, manifold(), gl.STATIC_DRAW)
  const stride = 6 * Float32Array.BYTES_PER_ELEMENT
  gl.vertexAttribPointer(0, 3, gl.FLOAT, false, stride, 0)
  gl.vertexAttribPointer(1, 2, gl.FLOAT, false, stride, 12)
  gl.vertexAttribPointer(2, 1, gl.FLOAT, false, stride, 20)
  for (let attribute = 0; attribute < 3; attribute++) gl.enableVertexAttribArray(attribute)
  gl.clearColor(0, 0, 0, 0)
  gl.enable(gl.BLEND)
  gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA)
  const viewport = gl.getUniformLocation(program, 'viewport')
  const orbit = gl.getUniformLocation(program, 'orbitCenter')
  const dockCenter = gl.getUniformLocation(program, 'dockCenter')
  const scales = gl.getUniformLocation(program, 'scales')
  const angles = gl.getUniformLocation(program, 'angles')
  const blend = gl.getUniformLocation(program, 'blend')
  const fade = gl.getUniformLocation(program, 'fade')
  const ink = paint.split(',').map(channel => Number(channel) / 255)
  gl.uniform3f(gl.getUniformLocation(program, 'ink'), ink[0], ink[1], ink[2])

  return { dispose, draw(width: number, height: number, time: number, pointer: { x: number; y: number }, progress: number, dock?: DOMRect) {
    const density = Math.min(devicePixelRatio, 2)
    const pixelWidth = Math.max(1, Math.round(width * density))
    const pixelHeight = Math.max(1, Math.round(height * density))
    if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
      canvas.width = pixelWidth
      canvas.height = pixelHeight
    }
    gl.viewport(0, 0, pixelWidth, pixelHeight)
    gl.clear(gl.COLOR_BUFFER_BIT)
    const portrait = width < 780
    const radius = Math.min(width * (portrait ? .45 : .38), height * .58) / 3.35
    gl.uniform2f(viewport, width, height)
    gl.uniform2f(orbit, width * (portrait ? .55 : .70), height * (portrait ? .39 : .49))
    gl.uniform2f(dockCenter, (dock?.left ?? 12) + (dock?.width ?? 40) / 2, (dock?.top ?? 15) + (dock?.height ?? 40) / 2)
    gl.uniform2f(scales, radius, (dock?.width ?? 40) / 40)
    gl.uniform2f(angles, time * .00016 + pointer.x * .24, -.26 + pointer.y * .28)
    gl.uniform1f(blend, 1 - (1 - progress) ** 3)
    gl.uniform1f(fade, 1 - progress ** 6)
    for (let ring = 0; ring < rings; ring++) gl.drawArrays(gl.LINE_STRIP, ring * (samples + 1), samples + 1)
  } }
}
