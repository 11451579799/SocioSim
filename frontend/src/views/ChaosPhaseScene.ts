import {
  BufferAttribute, BufferGeometry, Color, ConeGeometry, Float32BufferAttribute, Group, Line, LineBasicMaterial,
  LineSegments, Matrix4, Mesh, MeshBasicMaterial, OrthographicCamera, Points, PointsMaterial, Quaternion, Raycaster,
  RingGeometry, Scene, ShaderMaterial, SphereGeometry, Vector2, Vector3, WebGLRenderer,
} from 'three'
import type { Material } from 'three'
import { OrbitControls } from 'three/addons/controls/OrbitControls.js'
import type { LyapunovBasin } from '../lib/types'

type Samples = readonly (readonly [number, number, number])[]
export type PhaseView = 'perspective' | 'xy' | 'xz' | 'yz'
export type PhaseSignal = 'bounded' | 'unstable' | 'breakdown'
type ThemePalette = {
  grid: string; frame: string; axis: readonly [string, string, string];
  head: string; tail: string; unstable: string; breakdown: string; tracer: string;
  basin: readonly [string, string, string];
}
const palettes: Record<'daylight' | 'obsidian', ThemePalette> = {
  obsidian: {
    grid: '#4a4034', frame: '#bfb19d', axis: ['#f09a60', '#83c6ac', '#82aedd'],
    head: '#83c6ac', tail: '#b5a38b', unstable: '#e5bc74', breakdown: '#ff9586', tracer: '#f5ebda',
    basin: ['#83c6ac', '#4a4034', '#ff9586'],
  },
  daylight: {
    grid: '#ac9b85', frame: '#63574a', axis: ['#9e4627', '#216650', '#315d92'],
    head: '#216650', tail: '#756756', unstable: '#8f5e1e', breakdown: '#a23729', tracer: '#251e18',
    basin: ['#216650', '#cfc1ae', '#a23729'],
  },
}

const extent = 1.37
const sampleExtent = 1.31
const dimensions = [0, 1, 2] as const
const directions: Record<PhaseView, Vector3> = {
  perspective: new Vector3(4.9, 3.4, 6.7),
  xy: new Vector3(0, 0, 1),
  xz: new Vector3(0, 1, .00001),
  yz: new Vector3(1, 0, 0),
}
const origin = new Vector3(-extent, -extent, -extent)
const axisEnds = dimensions.map(axis => origin.clone().setComponent(axis, extent + .12))

function disposeGroup(group: Group) {
  const geometries = new Set<BufferGeometry>()
  const materials = new Set<Material>()
  group.traverse(object => {
    if (!(object instanceof Mesh || object instanceof Line || object instanceof Points)) return
    geometries.add(object.geometry)
    const entries = Array.isArray(object.material) ? object.material : [object.material]
    for (const material of entries) materials.add(material)
  })
  for (const geometry of geometries) geometry.dispose()
  for (const material of materials) material.dispose()
  group.clear()
}

function normalize(samples: Samples, basin?: LyapunovBasin) {
  const min = [Infinity, Infinity, Infinity]
  const max = [-Infinity, -Infinity, -Infinity]
  for (const sample of samples) {
    for (const axis of dimensions) {
      min[axis] = Math.min(min[axis], sample[axis])
      max[axis] = Math.max(max[axis], sample[axis])
    }
  }
  if (basin) {
    min[0] = Math.min(min[0], basin.x_min)
    min[2] = Math.min(min[2], basin.z_min)
    max[0] = Math.max(max[0], basin.x_max)
    max[2] = Math.max(max[2], basin.z_max)
  }
  const coordinate = (value: number, axis: number) => max[axis] === min[axis] ? 0
    : (2 * ((value - min[axis]) / (max[axis] - min[axis])) - 1) * sampleExtent
  const points = samples.map(([x, y, z]) => new Vector3(coordinate(x, 0), coordinate(y, 1), coordinate(z, 2)))
  return { points, coordinate }
}

function createBasin(basin: LyapunovBasin, coordinate: (value: number, axis: number) => number) {
  const positions: number[] = []
  const values: number[] = []
  const floor = -extent + .002
  const cellEdge = (index: number, count: number, low: number, high: number) =>
    low + (high - low) * (count === 1 ? index : Math.min(1, Math.max(0, (index - .5) / (count - 1))))
  const x = Array.from({ length: basin.width + 1 }, (_, i) =>
    coordinate(cellEdge(i, basin.width, basin.x_min, basin.x_max), 0))
  const z = Array.from({ length: basin.height + 1 }, (_, i) =>
    coordinate(cellEdge(i, basin.height, basin.z_min, basin.z_max), 2))
  for (let row = 0; row < basin.height; row++) {
    for (let col = 0; col < basin.width; col++) {
      const value = basin.lambda[row * basin.width + col]
      if (typeof value !== 'number' || !Number.isFinite(value)) continue
      const left = x[col], right = x[col + 1], near = z[row], far = z[row + 1]
      positions.push(left, floor, near, left, floor, far, right, floor, near,
        right, floor, near, left, floor, far, right, floor, far)
      values.push(value)
    }
  }
  if (!values.length) return undefined
  const magnitudes = values.map(Math.abs).sort((a, b) => a - b)
  const scale = magnitudes[Math.floor(.95 * (magnitudes.length - 1))] || 1
  const geometry = new BufferGeometry()
  geometry.setAttribute('position', new Float32BufferAttribute(positions, 3))
  const colors = new BufferAttribute(new Float32Array(positions.length), 3)
  geometry.setAttribute('color', colors)
  const mesh = new Mesh(geometry, new MeshBasicMaterial({ vertexColors: true, transparent: true, opacity: .67, depthWrite: false }))
  mesh.renderOrder = -1

  return {
    mesh,
    setColors(palette: ThemePalette['basin']) {
      const [stable, zero, unstable] = palette.map(value => new Color(value))
      const color = new Color()
      for (const [index, value] of values.entries()) {
        color.copy(zero).lerp(value < 0 ? stable : unstable, Math.min(1, Math.sqrt(Math.abs(value) / scale)))
        for (let vertex = index * 6; vertex < (index + 1) * 6; vertex++) colors.setXYZ(vertex, color.r, color.g, color.b)
      }
      colors.needsUpdate = true
    },
  }
}

function pairedGrid(constant: number) {
  const a = (constant + 1) % 3
  const b = (constant + 2) % 3
  const points: Vector3[] = []
  for (let step = 0; step <= 10; step++) {
    const scalar = extent * (step / 5 - 1)
    points.push(origin.clone().setComponent(a, scalar), origin.clone().setComponent(a, scalar).setComponent(b, extent))
    points.push(origin.clone().setComponent(b, scalar), origin.clone().setComponent(b, scalar).setComponent(a, extent))
  }
  return new BufferGeometry().setFromPoints(points)
}

function createChamber() {
  const group = new Group()
  const gridMaterial = new LineBasicMaterial({ transparent: true, opacity: .48, depthWrite: false })
  const frameMaterial = new LineBasicMaterial({ transparent: true, opacity: .45, depthWrite: false })
  for (const axis of dimensions) {
    const grid = new LineSegments(pairedGrid(axis), gridMaterial)
    if (axis === 1) grid.position.y = .006
    group.add(grid)
  }
  const frame: Vector3[] = []
  for (const axis of dimensions) {
    const a = (axis + 1) % 3
    const b = (axis + 2) % 3
    for (const edge of [[-extent, extent], [extent, -extent], [extent, extent]]) {
      const start = origin.clone().setComponent(a, edge[0]).setComponent(b, edge[1])
      frame.push(start, start.clone().setComponent(axis, extent))
    }
  }
  group.add(new LineSegments(new BufferGeometry().setFromPoints(frame), frameMaterial))
  const axes = axisEnds.map(end => {
    const material = new LineBasicMaterial({ transparent: true, opacity: .9 })
    group.add(new Line(new BufferGeometry().setFromPoints([origin, end]), material))
    return material
  })
  return { group, gridMaterial, frameMaterial, axes }
}

const vertexShader = `
  attribute float phase;
  varying float t;
  varying vec3 normalVS;
  varying vec3 viewVS;
  void main() {
    vec4 vertexVS = modelViewMatrix * vec4(position, 1.0);
    normalVS = normalize(normalMatrix * normal);
    viewVS = -vertexVS.xyz;
    t = phase;
    gl_Position = projectionMatrix * vertexVS;
  }`
const fragmentShader = `
  uniform vec3 uStart;
  uniform vec3 uEnd;
  uniform float uSweep;
  uniform float uMotion;
  varying float t;
  varying vec3 normalVS;
  varying vec3 viewVS;
  void main() {
    vec3 N = normalize(normalVS);
    vec3 light = normalize(vec3(-0.42, 0.76, 0.48));
    float lambert = max(dot(N, light), 0.0);
    float rim = pow(1.0 - abs(dot(N, normalize(viewVS))), 2.2);
    float lattice = 0.88 + 0.12 * sin(t * 220.0);
    float distanceToFlow = abs(fract(t - uSweep + 0.5) - 0.5);
    float flow = exp(-105.0 * distanceToFlow) * uMotion;
    vec3 metal = mix(uStart, uEnd, pow(t, 0.73));
    gl_FragColor = vec4(metal * ((0.75 + 0.23 * lambert) * lattice + 0.08 * rim + 0.25 * flow), mix(.50, 1.0, t));
    #include <tonemapping_fragment>
    #include <colorspace_fragment>
  }`

function tubeFromSamples(points: Vector3[]) {
  const sampleIndices: number[] = []
  const trace: Vector3[] = []
  for (let index = 0; index < points.length; index++) {
    if (!trace.length || points[index].distanceToSquared(trace[trace.length - 1]) > 1e-8) {
      trace.push(points[index])
      sampleIndices.push(index)
    }
  }
  if (trace.length < 2) return null

  const facesPerRing = 8
  const positions = new Float32Array(trace.length * facesPerRing * 3)
  const normals = new Float32Array(positions.length)
  const phases = new Float32Array(trace.length * facesPerRing)
  const faces = new Uint32Array((trace.length - 1) * facesPerRing * 6)
  const tangent = new Vector3()
  const normal = new Vector3()
  const binormal = new Vector3()
  const radial = new Vector3()
  const vertex = new Vector3()
  const vertical = new Vector3(0, 1, 0)
  const horizontal = new Vector3(1, 0, 0)
  let faceIndex = 0

  for (let index = 0; index < trace.length; index++) {
    const point = trace[index]
    const phase = sampleIndices[index] / (points.length - 1)
    const radius = .007 + .013 * phase
    const next = trace[index + 1] ?? point
    const previous = trace[index - 1] ?? point
    tangent.subVectors(next, previous).normalize()
    if (tangent.lengthSq() === 0) tangent.subVectors(point, previous).normalize()
    normal.addScaledVector(tangent, -normal.dot(tangent))
    if (normal.lengthSq() < .001) normal.crossVectors(tangent, Math.abs(tangent.y) < .9 ? vertical : horizontal)
    normal.normalize()
    binormal.crossVectors(tangent, normal).normalize()
    for (let side = 0; side < facesPerRing; side++) {
      const theta = Math.PI * 2 * side / facesPerRing
      const ringIndex = index * facesPerRing
      const a = ringIndex + side
      radial.copy(normal).multiplyScalar(Math.cos(theta)).addScaledVector(binormal, Math.sin(theta))
      radial.toArray(normals, a * 3)
      vertex.copy(point).addScaledVector(radial, radius).toArray(positions, a * 3)
      phases[a] = phase
      if (index === trace.length - 1) continue
      const b = ringIndex + (side + 1) % facesPerRing
      faces[faceIndex++] = a
      faces[faceIndex++] = b
      faces[faceIndex++] = a + facesPerRing
      faces[faceIndex++] = b
      faces[faceIndex++] = b + facesPerRing
      faces[faceIndex++] = a + facesPerRing
    }
  }

  const geometry = new BufferGeometry()
  geometry.setAttribute('position', new BufferAttribute(positions, 3))
  geometry.setAttribute('normal', new BufferAttribute(normals, 3))
  geometry.setAttribute('phase', new BufferAttribute(phases, 1))
  geometry.setIndex(new BufferAttribute(faces, 1))
  return geometry
}

function createProbe() {
  const up = new Vector3(0, 1, 0)
  const tangent = new Vector3()
  const material = new MeshBasicMaterial()
  const lineInk = new LineBasicMaterial({ transparent: true, opacity: .78 })
  const segment = new BufferGeometry().setFromPoints([new Vector3(), up])
  const velocity = new Group()
  const tip = new Mesh(new ConeGeometry(.028, .08, 10), material)
  velocity.add(new Line(segment, lineInk), tip)
  const drop = new Line(segment, lineInk)
  const foot = new Mesh(new RingGeometry(.031, .045, 24), material)
  foot.rotation.x = -Math.PI / 2
  const group = new Group().add(velocity, drop, foot)
  return {
    group, material, lineInk,
    update(point: Vector3, from: Vector3, to: Vector3, peakSpeed: number) {
      tangent.subVectors(to, from)
      const speed = tangent.length()
      velocity.visible = speed > 1e-6
      if (velocity.visible) {
        const length = .08 + .30 * Math.sqrt(speed / peakSpeed)
        velocity.position.copy(point)
        velocity.quaternion.setFromUnitVectors(up, tangent.divideScalar(speed))
        velocity.children[0].scale.y = length
        tip.position.y = length
      }
      foot.position.set(point.x, -extent + .01, point.z)
      drop.position.copy(foot.position)
      drop.scale.y = point.y - foot.position.y
    },
  }
}

export function createPhaseScene(host: HTMLDivElement, onPick: (index?: number, pin?: boolean) => void, onUnavailable: (unavailable: boolean) => void) {
  const contextCanvas = document.createElement('canvas')
  const context = contextCanvas.getContext('webgl2', { alpha: true, antialias: true, powerPreference: 'high-performance' })
  if (!context) return null
  const renderer = new WebGLRenderer({ canvas: contextCanvas, context, alpha: true, antialias: true })
  const canvas = renderer.domElement
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2))
  canvas.setAttribute('aria-hidden', 'true')
  host.prepend(canvas)

  const scene = new Scene()
  const camera = new OrthographicCamera(-2, 2, 2, -2, .05, 50)
  camera.position.copy(directions.perspective)
  const controls = new OrbitControls(camera, canvas)
  controls.enableDamping = true
  controls.dampingFactor = .12
  controls.enablePan = false
  controls.minZoom = .65
  controls.maxZoom = 5
  controls.zoomSpeed = .8
  controls.update()

  const chamber = createChamber()
  const orbit = new Group()
  scene.add(chamber.group, orbit)
  const preferences = window.matchMedia('(prefers-reduced-motion: reduce)')
  const axisLabels = [...host.querySelectorAll<HTMLElement>('.chaos-axis-marker')]
  const startRotation = new Quaternion()
  const endRotation = new Quaternion()
  const destination = new Vector3()
  const worldPoint = new Vector3()
  const rayEnd = new Vector3()
  const mouse = new Vector2()
  const ray = new Raycaster()
  let theme = palettes.obsidian
  let signal: PhaseSignal = 'bounded'
  let points: Vector3[] = []
  let peakSpeed = 0
  let inspected: number | undefined
  const probe = createProbe()
  scene.add(probe.group)
  probe.group.visible = false
  let pickPoints: Points | undefined
  let trajectoryMaterial: ShaderMaterial | undefined
  let basinLayer: ReturnType<typeof createBasin>
  let shadows: LineBasicMaterial[] = []
  let markers: { start: Mesh<SphereGeometry, MeshBasicMaterial>; end: Mesh<SphereGeometry, MeshBasicMaterial>;
    tracer: Mesh<SphereGeometry, MeshBasicMaterial>; cursor: Mesh<SphereGeometry, MeshBasicMaterial> } | undefined
  let projection = { time: 0, radius: 1, zoom: 1, depth: 1 }
  let projectionDepth = 1
  let cameraMode: PhaseView = 'perspective'
  let moving = false
  let invalidated = true
  let visible = false
  let gesture = false
  let pointer: PointerEvent | undefined
  let down: { x: number; y: number } | undefined
  let lastPick: number | undefined
  let advances = 0
  let width = 1
  let height = 1
  let frame = 0
  let previousTime = 0
  let stopped = false
  let onSamplesRendered: (() => void) | undefined

  function schedule() {
    if (frame || !visible || document.hidden || stopped) return
    frame = requestAnimationFrame(draw)
  }
  function invalidate() {
    invalidated = true
    schedule()
  }
  function setPalette(daylight: boolean) {
    theme = daylight ? palettes.daylight : palettes.obsidian
    chamber.gridMaterial.color.set(theme.grid)
    chamber.frameMaterial.color.set(theme.frame)
    chamber.axes.forEach((axis, index) => axis.color.set(theme.axis[index]))
    basinLayer?.setColors(theme.basin)
    const head = signal === 'breakdown' ? theme.breakdown : signal === 'unstable' ? theme.unstable : theme.head
    if (trajectoryMaterial) {
      trajectoryMaterial.uniforms.uStart.value.set(theme.tail)
      trajectoryMaterial.uniforms.uEnd.value.set(head)
    }
    if (markers) {
      markers.start.material.color.set(theme.tail)
      markers.end.material.color.set(head)
      markers.tracer.material.color.set(theme.tracer)
      markers.cursor.material.color.set(theme.tracer)
    }
    shadows.forEach((material, axis) => material.color.set(theme.axis[axis]))
    probe.material.color.set(theme.tracer)
    probe.lineInk.color.set(theme.tracer)
    invalidate()
  }

  function setSamples(samples: Samples, nextSignal: PhaseSignal, daylight: boolean, basin: LyapunovBasin | undefined, onRendered: () => void) {
    onSamplesRendered = onRendered
    disposeGroup(orbit)
    const phase = normalize(samples, basin)
    points = phase.points
    peakSpeed = 0
    for (let i = 1; i < points.length; i++) peakSpeed = Math.max(peakSpeed, points[i].distanceTo(points[i - 1]))
    inspected = undefined
    probe.group.visible = points.length > 0
    basinLayer = basin ? createBasin(basin, phase.coordinate) : undefined
    if (basinLayer) orbit.add(basinLayer.mesh)
    signal = nextSignal
    advances = 0
    shadows = []
    markers = undefined
    pickPoints = undefined
    trajectoryMaterial = undefined
    if (points.length) {
      const pickGeometry = new BufferGeometry().setFromPoints(points)
      pickPoints = new Points(pickGeometry, new PointsMaterial({ visible: false }))
      orbit.add(pickPoints)

      const tube = tubeFromSamples(points)
      if (tube) {
        trajectoryMaterial = new ShaderMaterial({
          vertexShader, fragmentShader, transparent: true,
          uniforms: { uStart: { value: new Color() }, uEnd: { value: new Color() }, uSweep: { value: 0 }, uMotion: { value: 1 } },
        })
        orbit.add(new Mesh(tube, trajectoryMaterial))
      }

      for (const axis of dimensions) {
        const shadowPositions = new Float32Array(points.length * 3)
        for (const [index, point] of points.entries()) {
          point.toArray(shadowPositions, index * 3)
          shadowPositions[index * 3 + axis] = -extent + .004
        }
        const shape = new BufferGeometry().setAttribute('position', new Float32BufferAttribute(shadowPositions, 3))
        const material = new LineBasicMaterial({ transparent: true, opacity: .48, depthWrite: false })
        shadows.push(material)
        orbit.add(new Line(shape, material))
      }

      const bead = new SphereGeometry(1, 14, 9)
      const start = new Mesh(bead, new MeshBasicMaterial({ wireframe: true }))
      const end = new Mesh(bead, new MeshBasicMaterial({ wireframe: signal !== 'breakdown' }))
      const tracer = new Mesh(bead, new MeshBasicMaterial())
      const cursor = new Mesh(bead, new MeshBasicMaterial({ wireframe: true }))
      start.position.copy(points[0])
      end.position.copy(points[points.length - 1])
      tracer.position.copy(points[0])
      start.scale.setScalar(.055)
      end.scale.setScalar(signal === 'breakdown' ? .065 : .058)
      tracer.scale.setScalar(.031)
      cursor.scale.setScalar(.075)
      cursor.visible = false
      orbit.add(start, end, tracer, cursor)
      markers = { start, end, tracer, cursor }
    }
    setPalette(daylight)
  }

  function setCursor(index?: number, inspecting = false) {
    inspected = inspecting ? index : undefined
    if (!markers) return
    markers.cursor.visible = index !== undefined && !!points[index]
    if (index !== undefined && points[index]) markers.cursor.position.copy(points[index])
    invalidate()
  }

  function setView(mode: PhaseView) {
    cameraMode = mode
    const radius = camera.position.length()
    destination.copy(directions[mode]).setLength(radius)
    startRotation.copy(camera.quaternion)
    endRotation.setFromRotationMatrix(new Matrix4().lookAt(destination, controls.target, camera.up))
    projection = { time: 0, radius, zoom: camera.zoom, depth: projectionDepth }
    if (preferences.matches) {
      camera.position.copy(destination)
      projectionDepth = mode === 'perspective' ? 1 : 0
      camera.zoom = 1
      camera.updateProjectionMatrix()
      controls.update()
      moving = false
    } else {
      moving = true
    }
    invalidate()
  }

  function syncProjection() {
    camera.updateProjectionMatrix()
    if (!projectionDepth) return
    // Move the center of projection continuously from the camera to infinity.
    // Optical scale at the target remains constant during the morph.
    const { near, far, position, projectionMatrix, projectionMatrixInverse } = camera
    const depth = projectionDepth / position.length()
    const affine = 1 - projectionDepth
    const elements = projectionMatrix.elements
    elements[10] = -(2 * affine + depth * (near + far)) / (far - near)
    elements[11] = -depth
    elements[14] = elements[10] * near - affine - depth * near
    elements[15] = affine
    projectionMatrixInverse.copy(projectionMatrix).invert()
  }

  function pick(event: PointerEvent) {
    if (!pickPoints) return undefined
    const bounds = canvas.getBoundingClientRect()
    mouse.set((event.clientX - bounds.left) / width * 2 - 1, 1 - (event.clientY - bounds.top) / height * 2)
    ray.ray.origin.set(mouse.x, mouse.y, -1).unproject(camera)
    rayEnd.set(mouse.x, mouse.y, 1).unproject(camera)
    ray.ray.direction.subVectors(rayEnd, ray.ray.origin).normalize()
    ray.params.Points = { threshold: Math.min(.09, 16 * (camera.top - camera.bottom) / (height * camera.zoom)) }
    let best: { distance: number; index?: number } | undefined
    for (const hit of ray.intersectObject(pickPoints, false)) {
      const distance = hit.distanceToRay ?? Infinity
      if (!best || distance < best.distance) best = { distance, index: hit.index }
    }
    return best?.index
  }

  function draw(time: number) {
    frame = 0
    if (stopped) return
    const delta = previousTime ? Math.min(time - previousTime, 40) : 0
    previousTime = time
    controls.enableDamping = !preferences.matches
    controls.dampingFactor = 1 - .88 ** ((delta || 1000 / 60) / (1000 / 60))
    if (moving) {
      projection.time += preferences.matches ? 1 : delta / 580
      const progress = Math.min(projection.time, 1)
      const eased = progress ** 3 * (10 + progress * (-15 + 6 * progress))
      camera.quaternion.slerpQuaternions(startRotation, endRotation, eased)
      camera.position.set(0, 0, projection.radius).applyQuaternion(camera.quaternion).add(controls.target)
      const targetDepth = cameraMode === 'perspective' ? 1 : 0
      projectionDepth = projection.depth + (targetDepth - projection.depth) * eased
      camera.zoom = projection.zoom + (1 - projection.zoom) * eased
      camera.updateProjectionMatrix()
      moving = progress < 1
      invalidated = true
    }
    const cameraChanged = !moving && controls.update()
    const flow = points.length > 1 && !preferences.matches && inspected === undefined
    if (flow) advances = (advances + delta / 6700) % 1
    if (trajectoryMaterial) {
      trajectoryMaterial.uniforms.uSweep.value = advances
      trajectoryMaterial.uniforms.uMotion.value = flow ? 1 : 0
    }
    if (markers) {
      const step = inspected ?? (flow ? advances * (points.length - 1) : 0)
      const low = Math.min(Math.floor(step), Math.max(0, points.length - 2))
      const from = points[low], to = points[Math.min(low + 1, points.length - 1)]
      markers.tracer.position.copy(from).lerp(to, step - low)
      probe.update(markers.tracer.position, from, to, peakSpeed)
    }
    const rebuildProjection = invalidated || cameraChanged
    if (rebuildProjection) syncProjection()
    if (rebuildProjection || flow) {
      renderer.render(scene, camera)
      const callback = onSamplesRendered
      onSamplesRendered = undefined
      callback?.()
    }
    if (rebuildProjection) {
      const projected: { x: number; y: number }[] = []
      for (const [index, label] of axisLabels.entries()) {
        label.hidden = (cameraMode === 'xy' && index === 2)
          || (cameraMode === 'xz' && index === 1) || (cameraMode === 'yz' && index === 0)
        if (label.hidden) continue
        worldPoint.copy(axisEnds[index]).project(camera)
        const projectedX = Math.min(width - 12, Math.max(12, (worldPoint.x + 1) * width / 2))
        const y = Math.min(height - 13, Math.max(13, (1 - worldPoint.y) * height / 2))
        const projectedY = [y, y - 23, y + 23, y - 46, y + 46].find(candidate =>
          candidate >= 13 && candidate <= height - 13
          && projected.every(other => Math.abs(other.x - projectedX) >= 22 || Math.abs(other.y - candidate) >= 22)) ?? y
        projected.push({ x: projectedX, y: projectedY })
        label.style.transform = 'translate(' + projectedX + 'px,' + projectedY + 'px) translate(-50%, -50%)'
      }
      invalidated = false
    }
    if (pointer && !gesture && !moving) {
      const index = pick(pointer)
      pointer = undefined
      if (index !== lastPick) {
        lastPick = index
        onPick(index)
      }
    }
    if (flow || moving || cameraChanged) schedule()
    else previousTime = 0
  }

  function resize() {
    width = Math.max(host.clientWidth, 1)
    height = Math.max(host.clientHeight, 1)
    const aspect = width / height
    const vertical = Math.max(2.26, 2.33 / aspect)
    camera.left = -vertical * aspect
    camera.right = vertical * aspect
    camera.top = vertical
    camera.bottom = -vertical
    camera.updateProjectionMatrix()
    renderer.setSize(width, height)
    invalidate()
  }

  function startOrbit() { gesture = true; moving = false }
  function endOrbit() { gesture = false; invalidate() }
  function moved(event: PointerEvent) { pointer = event; schedule() }
  function left() { pointer = undefined; down = undefined; lastPick = undefined; onPick(undefined) }
  function pressed(event: PointerEvent) { down = { x: event.clientX, y: event.clientY } }
  function released(event: PointerEvent) {
    if (!down) return
    if (Math.hypot(event.clientX - down.x, event.clientY - down.y) < 5) {
      const index = pick(event)
      if (index !== undefined) onPick(index, true)
    }
    down = undefined
  }
  function contextLost(event: Event) {
    event.preventDefault()
    stopped = true
    cancelAnimationFrame(frame)
    onUnavailable(true)
  }
  function contextRestored() {
    stopped = false
    frame = 0
    onUnavailable(false)
    resize()
  }
  const observer = new ResizeObserver(resize)
  const visibility = new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting
    previousTime = 0
    if (visible) invalidate()
    else { cancelAnimationFrame(frame); frame = 0 }
  })
  observer.observe(host)
  visibility.observe(host)
  controls.addEventListener('start', startOrbit)
  controls.addEventListener('end', endOrbit)
  controls.addEventListener('change', invalidate)
  canvas.addEventListener('pointermove', moved)
  canvas.addEventListener('pointerleave', left)
  canvas.addEventListener('pointercancel', left)
  canvas.addEventListener('pointerdown', pressed)
  canvas.addEventListener('pointerup', released)
  canvas.addEventListener('webglcontextlost', contextLost)
  canvas.addEventListener('webglcontextrestored', contextRestored)
  document.addEventListener('visibilitychange', invalidate)
  preferences.addEventListener('change', invalidate)
  resize()

  return {
    setSamples, setPalette, setCursor, setView,
    dispose() {
      stopped = true
      cancelAnimationFrame(frame)
      observer.disconnect()
      visibility.disconnect()
      document.removeEventListener('visibilitychange', invalidate)
      preferences.removeEventListener('change', invalidate)
      controls.removeEventListener('change', invalidate)
      controls.removeEventListener('start', startOrbit)
      controls.removeEventListener('end', endOrbit)
      canvas.removeEventListener('pointermove', moved)
      canvas.removeEventListener('pointerleave', left)
      canvas.removeEventListener('pointercancel', left)
      canvas.removeEventListener('pointerdown', pressed)
      canvas.removeEventListener('pointerup', released)
      canvas.removeEventListener('webglcontextlost', contextLost)
      canvas.removeEventListener('webglcontextrestored', contextRestored)
      controls.dispose()
      disposeGroup(orbit)
      disposeGroup(probe.group)
      disposeGroup(chamber.group)
      renderer.dispose()
      renderer.forceContextLoss()
      canvas.remove()
    },
  }
}
