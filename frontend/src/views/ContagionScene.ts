import {
  BoxGeometry, BufferGeometry, Color, DoubleSide, Group, InstancedMesh, LineBasicMaterial, LineSegments,
  Mesh, MeshBasicMaterial, Object3D, OctahedronGeometry, OrthographicCamera, PlaneGeometry, Raycaster,
  RingGeometry, Scene, Vector2, Vector3, WebGLRenderer,
} from 'three'
import { OrbitControls } from 'three/addons/controls/OrbitControls.js'
import type { MesoEdge, MesoEvent, MesoLayer, MesoMode, MesoNode, MesoResult, MesoSnapshot } from '../lib/types'

export const mesoLayers = [
  { id: 'supply', name: '供应网络', english: 'Supply', y: 3.6 },
  { id: 'trade_credit', name: '商业信用', english: 'Trade credit', y: 0 },
  { id: 'bank_credit', name: '银行信用与同业清算', english: 'Bank credit', y: -3.6 },
] as const
type VisualLayer = typeof mesoLayers[number]['id']
const visualLayer = (layer: MesoLayer): VisualLayer => layer === 'interbank' ? 'bank_credit' : layer

export interface ContagionFrame {
  result: MesoResult
  snapshot: MesoSnapshot
  trail: readonly MesoEvent[]
  actorId?: string
}

interface Palette {
  background: string
  trace: string
  warning: string
  negative: string
  resolved: string
  grid: string
  layers: Record<VisualLayer, string>
}

const palettes: Record<'daylight' | 'obsidian', Palette> = {
  daylight: {
    background: '#f1e9dc', trace: '#9e4627', warning: '#996920', negative: '#a23729', resolved: '#216650',
    grid: '#8c7b67', layers: { supply: '#416377', trade_credit: '#885737', bank_credit: '#397167' },
  },
  obsidian: {
    background: '#171511', trace: '#f2a267', warning: '#e4ba71', negative: '#ff9586', resolved: '#83c6ac',
    grid: '#a18e71', layers: { supply: '#86a6b7', trade_credit: '#c58e68', bank_credit: '#7bb0a2' },
  },
}

const PLATE_WIDTH = 12.2
const PLATE_DEPTH = 6.4
const PAIR_SPACING = 14
const CAMERA_POSITION = new Vector3(4.2, 5.9, 25)

function graphPositions(nodes: readonly MesoNode[]) {
  const regions = new Map<string | null, MesoNode[]>()
  const banks: MesoNode[] = []
  for (const node of nodes) {
    if (node.type === 'bank') { banks.push(node); continue }
    const region = regions.get(node.region) ?? []
    if (!regions.has(node.region)) regions.set(node.region, region)
    region.push(node)
  }
  const positions = new Map<string, Vector3>()
  for (const { id, y } of mesoLayers) {
    let cluster = 0
    for (const region of regions.values()) {
      const angle = cluster++ * 2 * Math.PI / regions.size - Math.PI / 2
      const centerX = regions.size > 1 ? Math.cos(angle) * 4.15 : 0
      const centerZ = regions.size > 1 ? Math.sin(angle) * 1.56 : 0
      const actors = id === 'supply' ? region : region.filter(node => node.type === 'firm')
      actors.forEach((node, index) => {
        const distance = Math.sqrt((index + .5) / actors.length)
        const tangent = index * Math.PI * (3 - Math.sqrt(5))
        const x = centerX + Math.cos(tangent) * distance * 1.65
        const z = centerZ + Math.sin(tangent) * distance * .91
        positions.set(`${id}:${node.id}`, new Vector3(x, y + .12, z - (id === 'bank_credit' ? .42 : 0)))
      })
    }
  }
  banks.forEach((node, index) => {
    const x = (index - (banks.length - 1) / 2) * Math.min(3.1, 10.5 / Math.max(1, banks.length - 1))
    positions.set(`bank_credit:${node.id}`, new Vector3(x, mesoLayers[2].y + .18, 2.45))
  })
  return positions
}

function eventLayer(event: MesoEvent): VisualLayer {
  switch (event.type) {
    case 'BankImpaired':
    case 'BankDistressed':
    case 'BankProvisionReleased':
    case 'BankResolved':
    case 'BankLoanWrittenOff':
    case 'BankLoanRecovered':
    case 'CreditTightened':
    case 'InterbankSettled':
    case 'InterbankFunded':
    case 'InterbankRepaid':
    case 'InterbankDefaulted':
    case 'EmergencyLoanRepaid':
    case 'EmergencyLoanIssued': return 'bank_credit'
    case 'InvoiceCreated':
    case 'InvoiceDefaulted':
    case 'InvoiceMatured':
    case 'InvoiceSettled':
    case 'PaymentOverdue':
    case 'FirmIlliquid':
    case 'FirmInsolvent': return 'trade_credit'
    default: return 'supply'
  }
}

function drawEdge(points: Vector3[], from: Vector3, to: Vector3, arrowSize: number) {
  if (from === to) return
  points.push(from, to)
  if (!arrowSize) return
  const direction = new Vector3().subVectors(to, from).normalize()
  const tip = new Vector3().lerpVectors(from, to, .71)
  const stem = tip.clone().addScaledVector(direction, -arrowSize)
  const side = new Vector3(-direction.z, 0, direction.x).multiplyScalar(arrowSize * .52)
  points.push(tip, stem.clone().add(side), tip, stem.sub(side))
}

function replaceSegments(line: LineSegments, points: Vector3[]) {
  line.geometry.dispose()
  line.geometry = new BufferGeometry().setFromPoints(points)
  line.visible = points.length > 0
}

function makeSegments(material: LineBasicMaterial, points: Vector3[] = []) {
  return new LineSegments(new BufferGeometry().setFromPoints(points), material)
}

function plateGrid(y: number) {
  const points: Vector3[] = []
  for (let x = -PLATE_WIDTH / 2; x <= PLATE_WIDTH / 2 + .01; x += PLATE_WIDTH / 12) {
    points.push(new Vector3(x, y, -PLATE_DEPTH / 2), new Vector3(x, y, PLATE_DEPTH / 2))
  }
  for (let z = -PLATE_DEPTH / 2; z <= PLATE_DEPTH / 2 + .01; z += PLATE_DEPTH / 8) {
    points.push(new Vector3(-PLATE_WIDTH / 2, y, z), new Vector3(PLATE_WIDTH / 2, y, z))
  }
  return points
}

function causalHighlights(frame: ContagionFrame, edges: ReadonlyMap<string, MesoEdge>, positions: ReadonlyMap<string, Vector3>) {
  const points: Vector3[] = []
  const risers: Vector3[] = []
  const actors = new Set<string>()
  const lastByActor = new Map<string, Vector3>()
  const visited = new Set<string>()

  function mark(actor: string, layer: VisualLayer) {
    const key = `${layer}:${actor}`
    const position = positions.get(key)
    if (!position) return undefined
    actors.add(key)
    const previous = lastByActor.get(actor)
    if (previous && previous !== position) risers.push(previous, position)
    lastByActor.set(actor, position)
    return position
  }

  for (const event of frame.trail) {
    const edge = event.edge_id ? edges.get(event.edge_id) : undefined
    const layer = edge ? visualLayer(edge.layer) : eventLayer(event)
    const from = mark(edge?.source ?? event.source, layer)
    const to = mark(edge?.target ?? event.target, layer)
    const key = edge?.id ?? `${layer}:${event.source}:${event.target}`
    if (from && to && !visited.has(key)) {
      drawEdge(points, from, to, .28)
      visited.add(key)
    }
  }
  return { points, risers, actors }
}

function createNetwork(result: MesoResult) {
  const group = new Group()
  const positions = graphPositions(result.nodes)
  const knownEdges = new Map(result.edges.map(edge => [edge.id, edge]))
  const plate = new PlaneGeometry(PLATE_WIDTH, PLATE_DEPTH)
  plate.rotateX(-Math.PI / 2)
  const firmGeometry = new OctahedronGeometry(.08)
  const bankGeometry = new BoxGeometry(.26, .25, .26)
  const carrierMaterial = new MeshBasicMaterial()
  const transform = new Object3D()
  const color = new Color()
  const ringGeometry = new RingGeometry(.15, .185, 20)
  ringGeometry.rotateX(-Math.PI / 2)
  const ringMaterial = new MeshBasicMaterial({ side: DoubleSide, depthTest: false })
  const ringLimit = 192
  const rings = new InstancedMesh(ringGeometry, ringMaterial, ringLimit)
  rings.frustumCulled = false
  rings.count = 0
  rings.renderOrder = 5
  const gridMaterial = new LineBasicMaterial({ opacity: .19, transparent: true, depthWrite: false })
  const highlights = makeSegments(new LineBasicMaterial({ depthTest: false }))
  const risers = makeSegments(new LineBasicMaterial({ opacity: .54, transparent: true, depthTest: false }))
  highlights.renderOrder = 4
  risers.renderOrder = 3
  group.add(highlights, risers, rings)
  const batches: { mesh: InstancedMesh; nodes: MesoNode[]; layer: VisualLayer }[] = []
  const plates = mesoLayers.map(({ id, y }) => {
    const plateMaterial = new MeshBasicMaterial({ opacity: .055, transparent: true, depthWrite: false, side: DoubleSide })
    const surface = new Mesh(plate, plateMaterial)
    surface.position.y = y
    group.add(surface, makeSegments(gridMaterial, plateGrid(y + .01)))
    const lines = makeSegments(new LineBasicMaterial({ opacity: .44, transparent: true, depthWrite: false }))
    lines.renderOrder = 1
    group.add(lines)
    const actors = result.nodes.filter(node => node.type !== 'bank' && positions.has(`${id}:${node.id}`))
    const banks = id === 'bank_credit' ? result.nodes.filter(node => node.type === 'bank') : []
    for (const [geometry, nodes] of [[firmGeometry, actors], [bankGeometry, banks]] as const) {
      if (!nodes.length) continue
      const mesh = new InstancedMesh(geometry, carrierMaterial, nodes.length)
      nodes.forEach((node, index) => {
        transform.position.copy(positions.get(`${id}:${node.id}`)!)
        transform.scale.setScalar(node.type === 'household' ? .42 : 1)
        transform.updateMatrix()
        mesh.setMatrixAt(index, transform.matrix)
      })
      mesh.computeBoundingSphere()
      group.add(mesh)
      batches.push({ mesh, nodes, layer: id })
    }
    return { id, lines, plateMaterial }
  })
  let lastSnapshot: MesoSnapshot | undefined
  let balances = new Map<string, MesoSnapshot['nodes'][number]>()

  function update(frame: ContagionFrame, palette: Palette) {
    const snapshotChanged = frame.snapshot !== lastSnapshot
    const tracing = frame.trail.length > 0
    for (const { id, lines, plateMaterial } of plates) {
      plateMaterial.color.set(palette.layers[id])
      lines.material.color.set(palette.layers[id])
      lines.material.opacity = tracing ? .16 : .32
      if (!snapshotChanged) continue
      const points: Vector3[] = []
      const edgeStride = Math.max(1, Math.ceil(frame.snapshot.edges.length / 240))
      for (let index = 0; index < frame.snapshot.edges.length; index += edgeStride) {
        const edge = frame.snapshot.edges[index]
        if (visualLayer(edge.layer) !== id) continue
        const from = positions.get(`${id}:${edge.source}`)
        const to = positions.get(`${id}:${edge.target}`)
        if (from && to) drawEdge(points, from, to, 0)
      }
      replaceSegments(lines, points)
    }
    if (snapshotChanged) {
      balances = new Map(frame.snapshot.nodes.map(node => [node.id, node]))
      lastSnapshot = frame.snapshot
    }
    const selected = causalHighlights(frame, knownEdges, positions)
    let neighboringEdges = 0
    if (frame.actorId) {
      for (const edge of frame.snapshot.edges) {
        if (edge.source !== frame.actorId && edge.target !== frame.actorId) continue
        const id = visualLayer(edge.layer)
        const fromKey = `${id}:${edge.source}`
        const toKey = `${id}:${edge.target}`
        const from = positions.get(fromKey)
        const to = positions.get(toKey)
        if (!from || !to) continue
        selected.actors.add(fromKey)
        selected.actors.add(toKey)
        drawEdge(selected.points, from, to, .12)
        if (++neighboringEdges >= 24) break
      }
    }
    gridMaterial.color.set(palette.grid)
    ringMaterial.color.set(palette.trace)
    highlights.material.color.set(palette.trace)
    risers.material.color.set(palette.trace)
    replaceSegments(highlights, selected.points)
    replaceSegments(risers, selected.risers)
    rings.count = 0
    const background = new Color(palette.background)
    for (const { mesh, nodes, layer } of batches) {
      nodes.forEach((node, index) => {
        const key = `${layer}:${node.id}`
        const status = balances.get(node.id)?.status
        const focus = selected.actors.has(key) || frame.actorId === node.id
        const shocked = frame.result.shock.supplier_id === node.id && layer === 'supply'
        color.set(focus || shocked ? palette.trace
          : status === 'insolvent' || status === 'distressed' ? palette.negative
          : status === 'illiquid' ? palette.warning
          : status === 'resolved' ? palette.resolved : palette.layers[layer])
        if (!focus && !shocked) color.lerp(background, node.type === 'household' ? .6 : .24)
        mesh.setColorAt(index, color)
        if ((focus || shocked) && rings.count < ringLimit) {
          transform.position.copy(positions.get(key)!)
          transform.position.y += .045
          transform.scale.setScalar(node.type === 'bank' ? 1.45 : 1)
          transform.updateMatrix()
          rings.setMatrixAt(rings.count++, transform.matrix)
        }
      })
      if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true
    }
    rings.instanceMatrix.needsUpdate = true
  }

  return {
    group, result, update,
    picks: batches.map(({ mesh, nodes }) => ({ mesh, nodes, mode: result.mode })),
    dispose() {
      const geometries = new Set<BufferGeometry>()
      const materials = new Set<MeshBasicMaterial | LineBasicMaterial>()
      group.traverse(object => {
        if (object instanceof InstancedMesh) object.dispose()
        if (object instanceof Mesh || object instanceof LineSegments) {
          geometries.add(object.geometry)
          materials.add(object.material)
        }
      })
      geometries.forEach(geometry => geometry.dispose())
      materials.forEach(material => material.dispose())
      group.removeFromParent()
    },
  }
}

export function createContagionScene(
  host: HTMLElement,
  onActor: (mode: MesoMode, id: string) => void,
  onUnavailable: () => void,
  onRendered: (result: MesoResult) => void,
) {
  const renderer = new WebGLRenderer({ antialias: true, powerPreference: 'low-power' })
  const canvas = renderer.domElement
  canvas.setAttribute('aria-hidden', 'true')
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 1.65))
  host.append(canvas)
  const scene = new Scene()
  scene.background = new Color(palettes.obsidian.background)
  renderer.setClearColor(palettes.obsidian.background, 1)
  renderer.clear()
  const camera = new OrthographicCamera(-7, 7, 7, -7, .1, 120)
  camera.position.copy(CAMERA_POSITION)
  const controls = new OrbitControls(camera, canvas)
  controls.enablePan = false
  controls.minZoom = .72
  controls.maxZoom = 2.1
  controls.minPolarAngle = Math.PI * .31
  controls.maxPolarAngle = Math.PI * .51
  const motion = window.matchMedia('(prefers-reduced-motion: reduce)')
  controls.enableDamping = !motion.matches
  controls.dampingFactor = .12
  controls.update()
  controls.saveState()
  const raycaster = new Raycaster()
  const pointer = new Vector2()
  const pressedAt = new Vector2()
  let networks: ReturnType<typeof createNetwork>[] = []
  let frames: readonly ContagionFrame[] = []
  let renderedResult: MesoResult | undefined
  let palette = palettes.obsidian
  let raf = 0
  let disposed = false
  let width = 0
  let height = 0

  function render() {
    raf = 0
    if (!disposed && width && height) {
      controls.update()
      renderer.render(scene, camera)
      const result = frames[0]?.result
      if (result && renderedResult !== result) {
        renderedResult = result
        onRendered(result)
      }
    }
  }

  function invalidate() {
    if (!disposed && !raf) raf = requestAnimationFrame(render)
  }

  function updateMotion() {
    controls.enableDamping = !motion.matches
    invalidate()
  }

  function resize() {
    const nextWidth = host.clientWidth
    const nextHeight = host.clientHeight
    if (!nextWidth || !nextHeight) return
    if (nextWidth !== width || nextHeight !== height) renderer.setSize(nextWidth, nextHeight, false)
    width = nextWidth
    height = nextHeight
    const aspect = width / height
    const halfWidth = networks.length > 1 ? 14.8 : 7.4
    const halfHeight = Math.max(6.25, halfWidth / aspect)
    camera.left = -halfHeight * aspect
    camera.right = halfHeight * aspect
    camera.top = halfHeight
    camera.bottom = -halfHeight
    camera.updateProjectionMatrix()
    invalidate()
  }

  function pick(event: PointerEvent) {
    const { left, top } = canvas.getBoundingClientRect()
    pointer.set(((event.clientX - left) / width) * 2 - 1, 1 - ((event.clientY - top) / height) * 2)
    raycaster.setFromCamera(pointer, camera)
    const picks = networks.flatMap(network => network.picks)
    const hit = raycaster.intersectObjects(picks.map(({ mesh }) => mesh), false)[0]
    if (!hit || hit.instanceId === undefined) return undefined
    const batch = picks.find(({ mesh }) => mesh === hit.object)
    return batch && { mode: batch.mode, node: batch.nodes[hit.instanceId] }
  }

  function onPointerDown(event: PointerEvent) {
    pressedAt.set(event.clientX, event.clientY)
  }

  function onPointerUp(event: PointerEvent) {
    if (event.button !== 0 || Math.hypot(event.clientX - pressedAt.x, event.clientY - pressedAt.y) > 6) return
    const actor = pick(event)
    if (actor) onActor(actor.mode, actor.node.id)
  }

  function onContextLost(event: Event) {
    event.preventDefault()
    onUnavailable()
  }

  const observer = new ResizeObserver(resize)
  observer.observe(host)
  canvas.addEventListener('pointerdown', onPointerDown)
  canvas.addEventListener('pointerup', onPointerUp)
  canvas.addEventListener('webglcontextlost', onContextLost)
  controls.addEventListener('change', invalidate)
  motion.addEventListener('change', updateMotion)
  resize()

  function update() {
    scene.background = new Color(palette.background)
    networks.forEach((network, index) => network.update(frames[index], palette))
    invalidate()
  }

  return {
    setFrames(next: readonly ContagionFrame[]) {
      const changed = next.length !== networks.length || next.some((frame, index) => frame.result !== networks[index].result)
      frames = next
      if (changed) {
        canvas.dataset.agents = String(next.reduce((count, { result }) => count + result.nodes.length, 0))
        networks.forEach(network => network.dispose())
        networks = next.map((frame, index) => {
          const network = createNetwork(frame.result)
          network.group.position.x = (index - (next.length - 1) / 2) * PAIR_SPACING
          scene.add(network.group)
          return network
        })
        resize()
      }
      update()
    },
    setDaylight(daylight: boolean) {
      const next = palettes[daylight ? 'daylight' : 'obsidian']
      if (palette === next) return
      palette = next
      update()
    },
    resetCamera() { controls.reset() },
    dispose() {
      if (disposed) return
      disposed = true
      cancelAnimationFrame(raf)
      observer.disconnect()
      canvas.removeEventListener('pointerdown', onPointerDown)
      canvas.removeEventListener('pointerup', onPointerUp)
      canvas.removeEventListener('webglcontextlost', onContextLost)
      controls.removeEventListener('change', invalidate)
      motion.removeEventListener('change', updateMotion)
      controls.dispose()
      networks.forEach(network => network.dispose())
      renderer.dispose()
      renderer.forceContextLoss()
      canvas.remove()
    },
  }
}
