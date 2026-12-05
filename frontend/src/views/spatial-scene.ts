import * as THREE from 'three'
import { OrbitControls } from 'three/addons/controls/OrbitControls.js'
import type { StateSnapshotDto } from '../lib/types'
import { createTerrain, mapPoint } from './spatial-terrain'

export type Region = StateSnapshotDto['regions'][number]
export type Corridor = StateSnapshotDto['corridors'][number]
export type MapMetric = 'load' | 'rent' | 'population'
export type MapCamera = 'relief' | 'plan' | 'focus'

export interface Hub {
  key: string
  region: Region
  load: number
  value: number
  elevation: number
  lon: number
  lat: number
}

export interface Link {
  key: string
  route: Corridor
  from: string
  to: string
}

export interface SpatialData {
  hubs: Hub[]
  links: Link[]
}

export function mapData(regions: Region[], corridors: Corridor[], metric: MapMetric): SpatialData {
  const hubs = regions.map(region => {
    const adjacent = corridors.filter(route => route.from_idx === region.index || route.to_idx === region.index)
    const capacity = adjacent.reduce((sum, route) => sum + route.capacity, 0)
    const load = capacity > 0 ? adjacent.reduce((sum, route) => sum + route.load_ratio * route.capacity, 0) / capacity : 0
    const value = metric === 'load' ? load : metric === 'rent' ? region.land_rent_index : region.population_share
    // Place the export hub just inland on the schematic Fujian outline.
    const [lon, lat] = region.id === 'se_coast' ? [117.6, 26.9] : [region.lon, region.lat]
    return { key: `hub:${region.id}`, region, load, value, elevation: 0, lon, lat }
  })
  const max = Math.max(0, ...hubs.map(hub => hub.value))
  for (const hub of hubs) hub.elevation = max > 0 ? 1.09 * Math.max(0, hub.value) / max : 0
  const byIndex = new Map(hubs.map(hub => [hub.region.index, hub.key]))
  const links = corridors.flatMap(route => {
    const from = byIndex.get(route.from_idx)
    const to = byIndex.get(route.to_idx)
    return from && to ? [{ key: `route:${route.from_idx}:${route.to_idx}`, route, from, to }] : []
  })
  return { hubs, links }
}

const arcSegments = 48
const tubeSides = 8
const arc = `
  uniform vec3 from;
  uniform vec3 to;
  uniform vec3 bow;
  vec3 arcPoint(float t) {
    return mix(from, to, t) + bow * sin(t * 3.14159265);
  }
`
const routeVertex = arc + `
  uniform float width;
  uniform float halo;
  varying float around;
  varying float progress;
  void main() {
    float t = position.x;
    around = position.y;
    progress = t;
    vec3 tangent = normalize(to - from + bow * 3.14159265 * cos(t * 3.14159265));
    vec3 side = normalize(cross(vec3(0.0, 1.0, 0.0), tangent));
    vec3 outwards = side * cos(around) + cross(tangent, side) * sin(around);
    // A tapered arrowhead on the tube stays legible even when flow is paused.
    float arrow = smoothstep(.58, .605, t) * (1.0 - smoothstep(.605, .70, t));
    vec3 p = arcPoint(t) + (width + (1.0 - halo) * .093 * arrow) * outwards;
    gl_Position = projectionMatrix * modelViewMatrix * vec4(p, 1.0);
  }
`
const routeFragment = `
  uniform vec3 tint;
  uniform float selected;
  uniform float halo;
  varying float around;
  varying float progress;
  void main() {
    float shade = 0.71 + .29 * cos(around - .9);
    float core = mix(.79, .99, selected) * smoothstep(0., .018, min(progress, 1. - progress));
    gl_FragColor = vec4(tint * (halo > 0.5 ? 1.0 : shade), halo > 0.5 ? .12 + .09 * selected : core);
    #include <colorspace_fragment>
  }
`
const fluxVertex = arc + `
  uniform float elapsed;
  uniform float velocity;
  uniform float count;
  uniform float density;
  uniform float size;
  varying float head;
  varying float present;
  void main() {
    float id = floor(position.x / 3.0);
    float tail = mod(position.x, 3.0);
    float t = fract(id / max(count, 1.0) + elapsed * velocity + position.y) - tail * .009;
    head = 1.0 - tail * .30;
    present = float(id < count && t > .018 && t < .982);
    gl_Position = projectionMatrix * modelViewMatrix * vec4(arcPoint(clamp(t, 0.0, 1.0)), 1.0);
    gl_PointSize = mix(2.1, size, head) * density;
  }
`
const fluxFragment = `
  uniform vec3 tint;
  varying float head;
  varying float present;
  void main() {
    float r = length(gl_PointCoord - vec2(0.5));
    float alpha = (1.0 - smoothstep(.15, .5, r)) * present * head;
    gl_FragColor = vec4(mix(tint, vec3(1.0, .91, .73), (1.0 - smoothstep(0., .32, r)) * .72), alpha);
    #include <colorspace_fragment>
  }
`

function routeGeometry() {
  const positions: number[] = []
  const indices: number[] = []
  const stride = tubeSides + 1
  for (let segment = 0; segment <= arcSegments; segment++) {
    for (let side = 0; side <= tubeSides; side++) {
      positions.push(segment / arcSegments, side / tubeSides * Math.PI * 2, 0)
      if (!segment || !side) continue
      const i = segment * stride + side
      indices.push(i - stride - 1, i - stride, i, i - stride - 1, i, i - 1)
    }
  }
  const geometry = new THREE.BufferGeometry()
  geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3))
  geometry.setIndex(indices)
  return geometry
}

function releaseObject(root: THREE.Object3D) {
  const geometries = new Set<THREE.BufferGeometry>()
  const materials = new Set<THREE.Material>()
  root.traverse(node => {
    const shape = node as THREE.Mesh
    if (shape.geometry) geometries.add(shape.geometry)
    if (Array.isArray(shape.material)) shape.material.forEach(material => materials.add(material))
    else if (shape.material) materials.add(shape.material)
  })
  geometries.forEach(geometry => geometry.dispose())
  materials.forEach(material => material.dispose())
}

export function corridorColor(load: number, light: boolean) {
  if (load >= .85) return light ? '#9e362a' : '#ff7967'
  if (load >= .55) return light ? '#935816' : '#ffbf66'
  return light ? '#146966' : '#6ed0ba'
}

const hubDatum = .08
const capDepth = .024
const capBevel = .009
const plinthRadius = .27
const plinthBevel = .016
const hubRotation = Math.PI / 9
const plinthTop = .066
const terrainClearance = .035

const hubPalettes = {
  obsidian: {
    plinth: '#28322e',
    normal: { body: '#437a72', edge: '#83b6a5', cap: '#a9c7b8' },
    selected: { body: '#a95c39', edge: '#f09a60', cap: '#efba90' },
  },
  daylight: {
    plinth: '#616357',
    normal: { body: '#346760', edge: '#477568', cap: '#a6bfb1' },
    selected: { body: '#945035', edge: '#9e4627', cap: '#d69a79' },
  },
}

function clippedPrism(halfWidth: number, cut: number, depth: number, bevel = 0) {
  const w = halfWidth
  const c = w - cut
  const outline = new THREE.Shape([
    new THREE.Vector2(-c, -w), new THREE.Vector2(c, -w),
    new THREE.Vector2(w, -c), new THREE.Vector2(w, c),
    new THREE.Vector2(c, w), new THREE.Vector2(-c, w),
    new THREE.Vector2(-w, c), new THREE.Vector2(-w, -c),
  ])
  const geometry = new THREE.ExtrudeGeometry(outline, {
    depth, bevelEnabled: bevel > 0, bevelSize: bevel, bevelThickness: bevel, bevelSegments: 1,
  })
  return geometry.rotateX(-Math.PI / 2)
}

function createHub(hub: Hub, terrainHeight: ReturnType<typeof createTerrain>, light: boolean) {
  const palette = light ? hubPalettes.daylight : hubPalettes.obsidian
  const anchor = mapPoint(hub.lon, hub.lat)
  const center = terrainHeight(anchor.x, anchor.z) ?? .17
  let low = center
  let high = center
  const extent = plinthRadius + plinthBevel
  const cos = Math.cos(hubRotation)
  const sin = Math.sin(hubRotation)
  // The rendered triangles can differ from the DEM at the center of the hub.
  // Level the plinth above the uphill edge and sink its underside below the downhill edge.
  for (let row = -2; row <= 2; row++) {
    for (let col = -2; col <= 2; col++) {
      const x = col * extent / 2
      const z = row * extent / 2
      const y = terrainHeight(anchor.x + x * cos + z * sin, anchor.z - x * sin + z * cos)
      if (y === undefined) continue
      low = Math.min(low, y)
      high = Math.max(high, y)
    }
  }
  anchor.y = high + terrainClearance - plinthTop
  const plinthBottom = Math.min(plinthTop - .125, low - anchor.y - terrainClearance)
  const group = new THREE.Group()
  group.position.copy(anchor)
  group.rotation.y = hubRotation

  const plinth = new THREE.Mesh(clippedPrism(plinthRadius, .065, plinthTop - plinthBottom - 2 * plinthBevel, plinthBevel), new THREE.MeshStandardMaterial({
    color: palette.plinth, roughness: .86,
  }))
  plinth.position.y = plinthBottom + plinthBevel
  const edge = new THREE.MeshStandardMaterial({ roughness: .46, metalness: .18 })
  const collar = new THREE.Mesh(clippedPrism(.226, .049, .017), edge)
  collar.position.y = hubDatum - .017
  const column = new THREE.Mesh(clippedPrism(.197, .045, 1), new THREE.MeshStandardMaterial({
    roughness: .56, metalness: .09,
  }))
  column.position.y = hubDatum
  const capFace = new THREE.MeshBasicMaterial()
  const cap = new THREE.Mesh(clippedPrism(.197, .045, capDepth, capBevel), [capFace, edge])
  const pickables = [plinth, collar, column, cap]
  group.add(...pickables)
  for (const object of pickables) object.userData.pick = hub.key

  const setHeight = (height: number) => {
    column.scale.y = height
    cap.position.y = hubDatum + height
  }
  const setSelected = (selected: boolean) => {
    const finish = selected ? palette.selected : palette.normal
    column.material.color.set(finish.body)
    edge.color.set(finish.edge)
    capFace.color.set(finish.cap)
  }
  const height = .13 + hub.elevation
  setHeight(height)
  return { group, anchor, lon: hub.lon, lat: hub.lat, height, targetHeight: height, pickables, setHeight, setSelected }
}

function createRoute(link: Link, palette: boolean) {
  const shared = {
    from: { value: new THREE.Vector3() },
    to: { value: new THREE.Vector3() },
    bow: { value: new THREE.Vector3() },
    tint: { value: new THREE.Color(corridorColor(link.route.load_ratio, palette)) },
    selected: { value: 0 },
  }
  const coreGeometry = routeGeometry()
  const buildTube = (halo: boolean) => {
    const width = { value: halo ? .083 : .021 }
    const mesh = new THREE.Mesh(coreGeometry, new THREE.ShaderMaterial({
      vertexShader: routeVertex, fragmentShader: routeFragment,
      uniforms: { ...shared, width, halo: { value: Number(halo) } },
      transparent: true, side: THREE.DoubleSide, depthWrite: false,
    }))
    mesh.frustumCulled = false
    mesh.renderOrder = halo ? 1 : 2
    return { mesh, width }
  }
  const { mesh: beam, width: beamWidth } = buildTube(false)
  const { mesh: glow, width: glowWidth } = buildTube(true)
  const elapsed = { value: 0 }
  const count = { value: 0 }
  const velocity = { value: .23 }
  const fluxGeometry = new THREE.BufferGeometry()
  const phase = ((link.route.from_idx + 2) * (link.route.to_idx + 7) * .071) % 1
  fluxGeometry.setAttribute('position', new THREE.Float32BufferAttribute(
    Array.from({ length: 54 }, (_, i) => [i, phase, 0]).flat(), 3,
  ))
  const density = { value: Math.min(window.devicePixelRatio, 2) }
  const flux = new THREE.Points(fluxGeometry, new THREE.ShaderMaterial({
    vertexShader: fluxVertex, fragmentShader: fluxFragment,
    uniforms: { ...shared, elapsed, count, velocity, density, size: { value: palette ? 5.8 : 7 } },
    transparent: true, depthWrite: false,
  }))
  flux.frustumCulled = false
  flux.renderOrder = 3

  const positions = new THREE.Float32BufferAttribute(new Float32Array((arcSegments + 1) * 3), 3)
  const geometry = new THREE.BufferGeometry()
  geometry.setAttribute('position', positions)
  const pickLine = new THREE.Line(geometry, new THREE.LineBasicMaterial({ visible: false }))
  pickLine.userData.pick = link.key
  const group = new THREE.Group().add(glow, beam, flux, pickLine)
  return { shared, elapsed, count, velocity, flux, beamWidth, glowWidth, group, pickLine, positions }
}

interface ProjectedHub {
  key: string
  x: number
  y: number
  footX: number
  footY: number
  visible: boolean
}

type ProjectAnchors = (anchors: ProjectedHub[], width: number, height: number) => void

export function createSpatialScene(
  host: HTMLDivElement,
  dem: DataView,
  light: boolean,
  onPick: (key: string) => void,
  onUnavailable: () => void,
  onProject: ProjectAnchors,
  onFirstFrame: () => void,
) {
  const renderer = new THREE.WebGLRenderer({ antialias: true, powerPreference: 'high-performance' })
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2))
  renderer.domElement.setAttribute('aria-hidden', 'true')
  host.append(renderer.domElement)

  const scene = new THREE.Scene()
  const terrainHeight = createTerrain(scene, dem, light)
  const horizon = new THREE.HemisphereLight(light ? '#fff7e2' : '#dbede5', light ? '#8b6b53' : '#806d5a', light ? 2.1 : 1.95)
  const keyLight = new THREE.DirectionalLight(light ? '#ffefcf' : '#ffe3bf', light ? 2.5 : 2.2)
  keyLight.position.set(-6, 9, -6)
  const edgeLight = new THREE.DirectionalLight('#b8dfce', .9)
  edgeLight.position.set(10, 3, 7)
  scene.add(horizon, keyLight, edgeLight)

  const camera = new THREE.PerspectiveCamera(40, 1, .1, 95)
  camera.position.set(0, 13, 14)
  const controls = new OrbitControls(camera, renderer.domElement)
  controls.enableDamping = true
  controls.dampingFactor = .11
  controls.enablePan = false
  controls.minDistance = 3.9
  controls.maxDistance = 66
  controls.minPolarAngle = .018
  controls.maxPolarAngle = Math.PI * .46
  controls.rotateSpeed = .70
  controls.zoomSpeed = .79

  const hubs = new Map<string, ReturnType<typeof createHub>>()
  const links = new Map<string, { visual: ReturnType<typeof createRoute>; link: Link }>()
  const projection = new THREE.Vector3()
  const towardScreenBottom = new THREE.Vector3()
  const pointer = new THREE.Vector2()
  const ray = new THREE.Raycaster()
  ray.params.Line = { threshold: .18 }
  let pose: { target: THREE.Vector3; radius: number; phi: number; theta: number } | undefined
  let previous = 0
  let elapsed = 0
  let renderedWidth = 0
  let renderedHeight = 0
  let onscreen = true
  let presented = false
  let disposed = false
  let frame = 0
  let pressing: { x: number; y: number } | undefined
  let mode: MapCamera = 'relief'
  const preference = window.matchMedia('(prefers-reduced-motion: reduce)')
  let pendingPick = false
  let settlingUntil = 0
  let anchorsDirty = true
  let previousData: SpatialData | undefined

  function defaultRadius() {
    return Math.max(17.4, 15 / Math.max(.48, camera.aspect))
  }

  function framing(next: MapCamera, active?: string) {
    mode = next
    if (next === 'focus' && active) {
      const hub = hubs.get(active)
      const route = links.get(active)
      if (hub) pose = { target: hub.anchor.clone().add(new THREE.Vector3(0, .78, 0)), radius: 7, phi: .83, theta: -.18 }
      else if (route) {
        const { from, to } = route.visual.shared
        const distance = from.value.distanceTo(to.value)
        const target = from.value.clone().lerp(to.value, .5)
        target.addScaledVector(route.visual.shared.bow.value, .42)
        pose = { target, radius: Math.max(5.9, distance * 1.65 + 2), phi: .87, theta: -.19 }
      }
    } else {
      pose = { target: new THREE.Vector3(.9, .36, -.26), radius: defaultRadius() * (next === 'plan' ? 1.06 : 1),
        phi: next === 'plan' ? .022 : .55, theta: next === 'plan' ? 0 : .19 }
    }
    wake()
  }

  function aim(delta: number) {
    if (!pose) return
    const easing = preference.matches ? 1 : 1 - Math.exp(-delta * 6.4)
    const spherical = new THREE.Spherical().setFromVector3(camera.position.clone().sub(controls.target))
    spherical.radius = THREE.MathUtils.lerp(spherical.radius, pose.radius, easing)
    spherical.phi = THREE.MathUtils.lerp(spherical.phi, pose.phi, easing)
    const turn = Math.atan2(Math.sin(pose.theta - spherical.theta), Math.cos(pose.theta - spherical.theta))
    spherical.theta += turn * easing
    controls.target.lerp(pose.target, easing)
    camera.position.setFromSpherical(spherical).add(controls.target)
    camera.lookAt(controls.target)
    if (preference.matches || (Math.abs(turn) < .002 && Math.abs(spherical.phi - pose.phi) < .002
      && Math.abs(spherical.radius - pose.radius) < .015 && controls.target.distanceToSquared(pose.target) < .0001)) pose = undefined
  }

  function project() {
    const anchors: ProjectedHub[] = []
    towardScreenBottom.setFromMatrixColumn(camera.matrixWorld, 1)
    towardScreenBottom.y = 0
    towardScreenBottom.normalize().multiplyScalar(-plinthRadius - .035)
    for (const [key, hub] of hubs) {
      projection.copy(hub.anchor)
      projection.y += hubDatum + hub.height + capDepth + capBevel
      projection.project(camera)
      const visible = projection.z > -1 && projection.z < 1 && Math.abs(projection.x) < .984 && Math.abs(projection.y) < .985
      const x = (projection.x + 1) * .5 * renderedWidth
      const y = (1 - projection.y) * .5 * renderedHeight
      projection.copy(hub.anchor).add(towardScreenBottom).project(camera)
      anchors.push({
        key, x, y, visible,
        footX: (projection.x + 1) * .5 * renderedWidth,
        footY: (1 - projection.y) * .5 * renderedHeight,
      })
    }
    onProject(anchors, renderedWidth, renderedHeight)
  }

  function updateRoute(link: Link, visual: ReturnType<typeof createRoute>) {
    const from = hubs.get(link.from)
    const to = hubs.get(link.to)
    if (!from || !to) return
    visual.shared.from.value.copy(from.anchor)
    visual.shared.from.value.y += from.height * .72 + hubDatum
    visual.shared.to.value.copy(to.anchor)
    visual.shared.to.value.y += to.height * .72 + hubDatum
    const a = visual.shared.from.value
    const b = visual.shared.to.value
    const dx = b.x - a.x
    const dz = b.z - a.z
    const distance = Math.hypot(dx, dz)
    const bend = Math.min(.68, distance * .15) * (link.route.to_idx % 2 ? 1 : -1)
    const bow = visual.shared.bow.value.set(-dz * bend / Math.max(.01, distance),
      Math.min(1.78, .46 + distance * .22), dx * bend / Math.max(.01, distance))
    for (let i = 0; i <= arcSegments; i++) {
      const t = i / arcSegments
      const curve = Math.sin(Math.PI * t)
      visual.positions.setXYZ(i, THREE.MathUtils.lerp(a.x, b.x, t) + bow.x * curve,
        THREE.MathUtils.lerp(a.y, b.y, t) + bow.y * curve,
        THREE.MathUtils.lerp(a.z, b.z, t) + bow.z * curve)
    }
    visual.positions.needsUpdate = true
    visual.pickLine.geometry.computeBoundingSphere()
  }

  function updateHeights(delta: number) {
    let adjusting = false
    let moved = false
    const blend = preference.matches ? 1 : 1 - Math.exp(-delta * 9)
    for (const hub of hubs.values()) {
      if (hub.height === hub.targetHeight) continue
      moved = true
      const height = THREE.MathUtils.lerp(hub.height, hub.targetHeight, blend)
      hub.height = Math.abs(height - hub.targetHeight) < .002 ? hub.targetHeight : height
      adjusting ||= hub.height !== hub.targetHeight
      hub.setHeight(hub.height)
    }
    return { adjusting, moved }
  }

  function getHit() {
    ray.setFromCamera(pointer, camera)
    const hubHits = ray.intersectObjects([...hubs.values()].flatMap(hub => hub.pickables), false)
    const linkHits = ray.intersectObjects([...links.values()].map(({ visual }) => visual.pickLine), false)
    return (hubHits[0] ?? linkHits[0])?.object.userData.pick as string | undefined
  }

  function render(now: number) {
    frame = 0
    if (disposed || !onscreen || document.hidden || !renderedWidth || !renderedHeight) return
    const delta = Math.min(.04, previous ? (now - previous) / 1_000 : 1 / 60)
    previous = now
    if (!preference.matches) elapsed += delta
    if (pose) {
      aim(delta)
      anchorsDirty = true
    } else {
      controls.enableDamping = !preference.matches
      if (controls.update(Math.max(.001, delta))) anchorsDirty = true
    }

    const { adjusting, moved } = updateHeights(delta)
    for (const { visual, link } of links.values()) {
      visual.elapsed.value = elapsed
      if (moved) updateRoute(link, visual)
    }
    renderer.render(scene, camera)
    if (anchorsDirty || moved) {
      project()
      anchorsDirty = false
    }
    if (!presented) {
      presented = true
      onFirstFrame()
    }
    if (pendingPick) {
      pendingPick = false
      host.dataset.hover = getHit() ? 'true' : 'false'
    }

    const flowing = [...links.values()].some(({ visual }) => visual.count.value > 0)
    if (pose || adjusting || now < settlingUntil || (!preference.matches && flowing)) wake()
    else previous = 0
  }

  function wake() {
    if (!frame && !disposed && onscreen && !document.hidden) frame = requestAnimationFrame(render)
  }

  function resize() {
    const { width, height } = host.getBoundingClientRect()
    if (!width || !height || (width === renderedWidth && height === renderedHeight)) return
    const initial = renderedWidth === 0
    const previousAspect = camera.aspect
    renderedWidth = width
    renderedHeight = height
    anchorsDirty = true
    camera.aspect = width / height
    camera.updateProjectionMatrix()
    renderer.setSize(width, height, false)
    if (initial) {
      framing('relief')
      if (pose) {
        controls.target.copy(pose.target)
        camera.position.setFromSphericalCoords(pose.radius, pose.phi, pose.theta).add(pose.target)
        camera.lookAt(pose.target)
        pose = undefined
      }
    } else if (mode !== 'focus' && Math.abs(camera.aspect - previousAspect) > .22) {
      framing(mode)
    }
    wake()
  }

  function setData(data: SpatialData, active: string | undefined) {
    const dataChanged = previousData !== data
    previousData = data
    if (dataChanged) anchorsDirty = true
    const names = new Set([...data.hubs, ...data.links].map(item => item.key))
    for (const [key, visual] of hubs) {
      if (names.has(key)) continue
      releaseObject(visual.group)
      scene.remove(visual.group)
      hubs.delete(key)
    }
    for (const [key, { visual }] of links) {
      if (names.has(key)) continue
      releaseObject(visual.group)
      scene.remove(visual.group)
      links.delete(key)
    }
    for (const hub of data.hubs) {
      let visual = hubs.get(hub.key)
      if (visual && (visual.lon !== hub.lon || visual.lat !== hub.lat)) {
        releaseObject(visual.group)
        scene.remove(visual.group)
        visual = undefined
      }
      if (!visual) {
        visual = createHub(hub, terrainHeight, light)
        hubs.set(hub.key, visual)
        scene.add(visual.group)
      }
      visual.targetHeight = .13 + hub.elevation
      visual.setSelected(active === hub.key)
    }
    for (const link of data.links) {
      let route = links.get(link.key)
      if (!route) {
        route = { visual: createRoute(link, light), link }
        links.set(link.key, route)
        scene.add(route.visual.group)
      }
      route.link = link
      const visual = route.visual
      visual.shared.tint.value.set(corridorColor(link.route.load_ratio, light))
      const focused = active === link.key
      visual.shared.selected.value = Number(focused)
      const pressure = THREE.MathUtils.clamp(link.route.load_ratio, 0, 1.5)
      visual.beamWidth.value = .016 + .024 * pressure + (focused ? .009 : 0)
      visual.glowWidth.value = visual.beamWidth.value + .023
      visual.count.value = link.route.current_load > 0 ? Math.round(4 + 10 * THREE.MathUtils.clamp(link.route.load_ratio, 0, 1.4)) : 0
      visual.velocity.value = .085 + .15 * pressure
      visual.flux.visible = visual.count.value > 0
      if (dataChanged) updateRoute(link, visual)
    }
    wake()
  }

  const canvas = renderer.domElement
  function updatePointer(event: PointerEvent) {
    const bounds = canvas.getBoundingClientRect()
    pointer.set((event.clientX - bounds.left) / bounds.width * 2 - 1, -(event.clientY - bounds.top) / bounds.height * 2 + 1)
  }
  function move(event: PointerEvent) {
    if (event.pointerType !== 'mouse') return
    updatePointer(event)
    pendingPick = true
    wake()
  }
  function leave() {
    pendingPick = false
    delete host.dataset.hover
  }
  function press(event: PointerEvent) {
    pressing = event.button === 0 ? { x: event.clientX, y: event.clientY } : undefined
  }
  function pick(event: PointerEvent) {
    const origin = pressing
    pressing = undefined
    if (!origin || Math.hypot(origin.x - event.clientX, origin.y - event.clientY) > 4) return
    updatePointer(event)
    const hit = getHit()
    if (hit) onPick(hit)
  }
  function turn() {
    pose = undefined
    settlingUntil = performance.now() + (preference.matches ? 0 : 700)
    wake()
  }
  function orbitChanged() { anchorsDirty = true; wake() }
  function resume() {
    previous = 0
    wake()
  }
  function contextLost(event: Event) {
    event.preventDefault()
    onUnavailable()
  }

  const observer = new ResizeObserver(resize)
  observer.observe(host)
  const visibility = new IntersectionObserver(entries => {
    onscreen = entries.some(entry => entry.isIntersecting)
    resume()
  })
  visibility.observe(host)
  canvas.addEventListener('pointerdown', press)
  canvas.addEventListener('pointermove', move)
  canvas.addEventListener('pointerleave', leave)
  canvas.addEventListener('pointerup', pick)
  canvas.addEventListener('webglcontextlost', contextLost)
  controls.addEventListener('start', turn)
  controls.addEventListener('end', turn)
  controls.addEventListener('change', orbitChanged)
  document.addEventListener('visibilitychange', resume)
  preference.addEventListener('change', resume)
  resize()

  return {
    framing,
    setData,
    dispose() {
      disposed = true
      cancelAnimationFrame(frame)
      observer.disconnect()
      visibility.disconnect()
      canvas.removeEventListener('webglcontextlost', contextLost)
      canvas.removeEventListener('pointerdown', press)
      canvas.removeEventListener('pointermove', move)
      canvas.removeEventListener('pointerleave', leave)
      canvas.removeEventListener('pointerup', pick)
      document.removeEventListener('visibilitychange', resume)
      preference.removeEventListener('change', resume)
      controls.removeEventListener('start', turn)
      controls.removeEventListener('end', turn)
      controls.removeEventListener('change', orbitChanged)
      controls.dispose()
      releaseObject(scene)
      scene.clear()
      renderer.dispose()
      renderer.forceContextLoss()
      canvas.remove()
    },
  }
}
