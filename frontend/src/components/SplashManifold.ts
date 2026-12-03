export type AsciiForm = 'manifold' | 'attractor' | 'sphere'

export interface AsciiPalette {
  shadow: string
  mid: string
  highlight: string
  crest: string
  wake: string
}

const TAU = Math.PI * 2
const RAMP = ' .·:;-=+*#%@'
const WAKE_GLYPHS = '+=*#%Δ≡01'

interface Ripple {
  x: number // normalized 0..1 of canvas
  y: number
  born: number
  strength: number
}

interface SurfaceVertex {
  x: number
  y: number
  z: number
  nx: number
  ny: number
  nz: number
  u: number
  v: number
}

function sampleForm(form: AsciiForm, u: number, v: number): [number, number, number] {
  if (form === 'sphere') {
    const theta = u
    const phi = (v / TAU) * Math.PI
    const wave = 1.95 + 0.34 * Math.sin(5 * theta + 3 * phi) * Math.sin(phi)
    const sinPhi = Math.sin(phi)
    return [
      wave * sinPhi * Math.cos(theta),
      wave * Math.cos(phi),
      wave * sinPhi * Math.sin(theta),
    ]
  }
  if (form === 'attractor') {
    // Sculptural trefoil / figure-eight phase-space ribbon
    const r = 1.55 + 0.58 * Math.cos(3 * u)
    const cx = r * Math.cos(2 * u)
    const cy = 0.92 * Math.sin(3 * u)
    const cz = r * Math.sin(2 * u)
    const tubeR = 0.44 + 0.12 * Math.sin(2 * u + v)
    return [
      cx + tubeR * Math.cos(v) * Math.cos(2 * u),
      cy + tubeR * Math.sin(v),
      cz + tubeR * Math.cos(v) * Math.sin(2 * u),
    ]
  }
  // Default: Parametric Equilibrium Torus-Manifold
  const R = 1.72 + 0.24 * Math.sin(3 * u)
  const r = 0.72 + 0.18 * Math.cos(2 * u - v)
  const x = (R + r * Math.cos(v)) * Math.cos(u)
  const y = r * Math.sin(v) + 0.34 * Math.sin(2 * u)
  const z = (R + r * Math.cos(v)) * Math.sin(u)
  return [x, y, z]
}

function buildSurface(form: AsciiForm, uSteps: number, vSteps: number): SurfaceVertex[] {
  const vertices: SurfaceVertex[] = []
  const eps = 0.015
  for (let ui = 0; ui < uSteps; ui++) {
    const u = (ui / uSteps) * TAU
    for (let vi = 0; vi < vSteps; vi++) {
      const v = (vi / vSteps) * TAU
      const [x, y, z] = sampleForm(form, u, v)
      const [ux, uy, uz] = sampleForm(form, u + eps, v)
      const [vx, vy, vz] = sampleForm(form, u, v + eps)
      const dux = ux - x, duy = uy - y, duz = uz - z
      const dvx = vx - x, dvy = vy - y, dvz = vz - z
      let nx = duy * dvz - duz * dvy
      let ny = duz * dvx - dux * dvz
      let nz = dux * dvy - duy * dvx
      const len = Math.hypot(nx, ny, nz) || 1
      nx /= len; ny /= len; nz /= len
      vertices.push({ x, y, z, nx, ny, nz, u: ui / uSteps, v: vi / vSteps })
    }
  }
  return vertices
}

const U_STEPS = 72
const V_STEPS = 36
const SURFACES: Record<AsciiForm, SurfaceVertex[]> = {
  manifold: buildSurface('manifold', U_STEPS, V_STEPS),
  attractor: buildSurface('attractor', U_STEPS, V_STEPS),
  sphere: buildSurface('sphere', U_STEPS, V_STEPS),
}

export interface AsciiStageController {
  setPalette: (palette: AsciiPalette) => void
  setForm: (form: AsciiForm) => void
  setPointer: (nx: number, ny: number, active: boolean) => void
  nudgeOrbit: (dx: number, dy: number) => void
  pulse: (nx: number, ny: number) => void
  draw: (width: number, height: number, time: number, exitProgress: number, area: DOMRect, reduced: boolean, dock?: DOMRect) => void
  getStaticAscii: () => string
  dispose: () => void
}

export function createAsciiStage(canvas: HTMLCanvasElement, initialPalette: AsciiPalette): AsciiStageController | null {
  const ctx = canvas.getContext('2d')
  if (!ctx) return null

  let palette = initialPalette
  let currentForm: AsciiForm = 'manifold'
  let fromSurface = SURFACES.manifold
  let targetSurface = SURFACES.manifold
  let morphProgress = 1

  let pointerX = 0.7
  let pointerY = 0.5
  let smoothPx = 0.7
  let smoothPy = 0.5
  let pointerActive = false
  let pointerEnergy = 0

  let orbitVelX = 0
  let orbitVelY = 0
  let orbitOffsetX = 0
  let orbitOffsetY = 0
  let lastDrag = 0

  const ripples: Ripple[] = []
  let lastTime = 0

  // Reusable per-frame cell buffers
  let bufCols = 0
  let bufRows = 0
  let zBuf = new Float32Array(0)
  let lumBuf = new Float32Array(0)
  let tintBuf = new Uint8Array(0) // 0=shadow, 1=mid, 2=highlight, 3=crest, 4=wake

  function ensureBuffers(cols: number, rows: number) {
    if (cols === bufCols && rows === bufRows) return
    bufCols = cols
    bufRows = rows
    const size = cols * rows
    zBuf = new Float32Array(size)
    lumBuf = new Float32Array(size)
    tintBuf = new Uint8Array(size)
  }

  function setPalette(next: AsciiPalette) {
    palette = next
  }

  function setForm(next: AsciiForm) {
    if (next === currentForm) return
    fromSurface = targetSurface
    currentForm = next
    targetSurface = SURFACES[next]
    morphProgress = 0
  }

  function setPointer(nx: number, ny: number, active: boolean) {
    if (active) {
      const dist = Math.hypot(nx - pointerX, ny - pointerY)
      pointerEnergy = Math.min(1, pointerEnergy + dist * 6.5)
      pointerX = nx
      pointerY = ny
    }
    pointerActive = active
  }

  function nudgeOrbit(dx: number, dy: number) {
    const now = performance.now()
    const dt = Math.max(1 / 120, Math.min(.08, (now - lastDrag) / 1000))
    lastDrag = now
    orbitOffsetX += dx * .006
    orbitOffsetY = Math.max(-1.05, Math.min(1.05, orbitOffsetY + dy * .005))
    orbitVelX = Math.max(-2, Math.min(2, dx * .006 / dt))
    orbitVelY = Math.max(-2, Math.min(2, dy * .005 / dt))
  }

  function pulse(nx: number, ny: number) {
    ripples.push({ x: nx, y: ny, born: performance.now(), strength: 1 })
    if (ripples.length > 5) ripples.shift()
  }

  function draw(width: number, height: number, time: number, exitProgress: number, area: DOMRect, reduced: boolean, dock?: DOMRect) {
    const dt = lastTime ? Math.max(0, Math.min(0.05, (time - lastTime) / 1000)) : 1 / 60
    lastTime = time

    if (morphProgress < 1) {
      morphProgress = reduced ? 1 : Math.min(1, morphProgress + dt * 2.4)
    }
    const morphEase = morphProgress < 1 ? 1 - (1 - morphProgress) ** 3 : 1

    // Smooth pointer & orbit inertia
    smoothPx += (pointerX - smoothPx) * Math.min(1, dt * 11)
    smoothPy += (pointerY - smoothPy) * Math.min(1, dt * 11)
    pointerEnergy = Math.max(0, pointerEnergy - dt * (pointerActive ? 1.4 : 2.6))

    if (reduced) { orbitVelX = orbitVelY = pointerEnergy = 0; ripples.length = 0 }
    else if (time - lastDrag > 30) {
      const decay = Math.exp(-7 * dt)
      orbitOffsetX += orbitVelX * (1 - decay) / 7
      orbitOffsetY = Math.max(-1.05, Math.min(1.05, orbitOffsetY + orbitVelY * (1 - decay) / 7))
      orbitVelX *= decay
      orbitVelY *= decay
    }

    const dpr = Math.min(window.devicePixelRatio || 1, 2)
    const pixelW = Math.max(1, Math.round(width * dpr))
    const pixelH = Math.max(1, Math.round(height * dpr))
    if (canvas.width !== pixelW || canvas.height !== pixelH) {
      canvas.width = pixelW
      canvas.height = pixelH
    }

    ctx!.setTransform(dpr, 0, 0, dpr, 0, 0)
    ctx!.clearRect(0, 0, width, height)

    const portrait = width < 860
    const cellW = portrait ? 9.5 : Math.max(9.5, Math.min(12.2, width / 128))
    const cellH = cellW * 1.62
    const cols = Math.max(24, Math.floor(width / cellW))
    const rows = Math.max(14, Math.floor(height / cellH))
    ensureBuffers(cols, rows)

    zBuf.fill(-999)
    lumBuf.fill(0)
    tintBuf.fill(0)

    const exitEase = 1 - (1 - exitProgress) ** 3
    const baseCx = area.x + area.width / 2
    const baseCy = area.y + area.height / 2
    const dockCx = (dock?.left ?? 28) + (dock?.width ?? 36) / 2
    const dockCy = (dock?.top ?? 24) + (dock?.height ?? 36) / 2
    const centerX = baseCx + (dockCx - baseCx) * exitEase
    const centerY = baseCy + (dockCy - baseCy) * exitEase

    const scale = Math.min(area.width, area.height) / 5.8 * (1 - exitEase * 0.88)

    const ax = time * 0.00028 + orbitOffsetX + (smoothPx - 0.5) * 0.55
    const ay = -0.34 + orbitOffsetY + (smoothPy - 0.5) * 0.48
    const az = time * 0.00011

    const ca = Math.cos(ax), sa = Math.sin(ax)
    const cb = Math.cos(ay), sb = Math.sin(ay)
    const cc = Math.cos(az), sc = Math.sin(az)

    // Key light direction (top-right-front) & secondary rim light
    const lx = 0.48, ly = -0.56, lz = -0.68

    // Prune expired ripples
    for (let i = ripples.length - 1; i >= 0; i--) {
      if (time - ripples[i].born > 1500) ripples.splice(i, 1)
    }

    const totalVerts = targetSurface.length
    for (let i = 0; i < totalVerts; i++) {
      const b = targetSurface[i]
      let vx = b.x, vy = b.y, vz = b.z
      let nx = b.nx, ny = b.ny, nz = b.nz
      if (morphEase < 1) {
        const a = fromSurface[i]
        vx = a.x + (b.x - a.x) * morphEase
        vy = a.y + (b.y - a.y) * morphEase
        vz = a.z + (b.z - a.z) * morphEase
        nx = a.nx + (b.nx - a.nx) * morphEase
        ny = a.ny + (b.ny - a.ny) * morphEase
        nz = a.nz + (b.nz - a.nz) * morphEase
      }

      // Gentle breathing harmonic displacement
      const breathe = 1 + 0.035 * Math.sin(time * 0.0014 + b.u * TAU * 2 + b.v * TAU)
      vx *= breathe; vy *= breathe; vz *= breathe

      // Rotate Y (ax), X (ay), Z (az)
      const x1 = vx * ca - vz * sa
      const z1 = vx * sa + vz * ca
      const y2 = vy * cb - z1 * sb
      const z2 = vy * sb + z1 * cb
      const rx = x1 * cc - y2 * sc
      const ry = x1 * sc + y2 * cc
      const rz = z2

      const nx1 = nx * ca - nz * sa
      const nz1 = nx * sa + nz * ca
      const ny2 = ny * cb - nz1 * sb
      const nz2 = ny * sb + nz1 * cb
      const rnx = nx1 * cc - ny2 * sc
      const rny = nx1 * sc + ny2 * cc
      const rnz = nz2

      const persp = 6.2 / (6.8 + rz * 0.68)
      const screenX = centerX + rx * scale * persp
      const screenY = centerY + ry * scale * persp

      const col = Math.floor(screenX / cellW)
      const row = Math.floor(screenY / cellH)
      if (col < 0 || col >= cols || row < 0 || row >= rows) continue

      const depth = -rz
      const idx = row * cols + col
      if (depth <= zBuf[idx]) continue

      zBuf[idx] = depth

      // Double-sided diffuse + Fresnel rim + traveling geodesic highlight
      const ndl = Math.abs(rnx * lx + rny * ly + rnz * lz)
      const rim = Math.pow(1 - Math.min(1, Math.abs(rnz)), 2.1)
      const pulsePhase = Math.abs((((b.u - time * 0.00014 + b.v * 0.3) % 1) + 1) % 1 - 0.5)
      const geoPulse = Math.exp(-90 * pulsePhase * pulsePhase) * 0.42
      const depthShade = Math.max(0.18, Math.min(1, 0.56 + depth * 0.16))

      const lum = Math.min(1, (0.14 + 0.72 * ndl + 0.38 * rim + geoPulse) * depthShade)
      lumBuf[idx] = lum

      if (geoPulse > 0.22 || lum > 0.86) tintBuf[idx] = 3
      else if (lum > 0.56) tintBuf[idx] = 2
      else if (rim > 0.42 || b.v > 0.5) tintBuf[idx] = 1
      else tintBuf[idx] = 0
    }

    // Interactive cursor magnetic illumination & click shockwaves across the grid
    const cursorCol = smoothPx * cols
    const cursorRow = smoothPy * rows
    const cursorRadius = portrait ? 6.5 : 8.5

    // Draw crisp monospace ASCII glyphs
    const fontSize = Math.round(cellW * 1.24)
    ctx!.font = `500 ${fontSize}px "JetBrains Mono", "Cascadia Mono", Consolas, monospace`
    ctx!.textBaseline = 'middle'
    ctx!.textAlign = 'center'

    const colors = [palette.shadow, palette.mid, palette.highlight, palette.crest, palette.wake]
    const globalFade = Math.max(0, 1 - exitProgress ** 3)
    const timeTick = Math.floor(time / 65)

    for (let r = 0; r < rows; r++) {
      const py = (r + 0.5) * cellH
      if (!exitProgress && (py - cellH / 2 < area.top || py + cellH / 2 > area.bottom)) continue
      const ny = py / height
      for (let c = 0; c < cols; c++) {
        const idx = r * cols + c
        const px = (c + 0.5) * cellW
        if (!exitProgress && (px - cellW / 2 < area.left || px + cellW / 2 > area.right)) continue
        const nx = px / width

        let lum = lumBuf[idx]
        let tint = tintBuf[idx]
        const hasSurface = zBuf[idx] > -900

        // Interactive cursor field (Good Fella wake!)
        let wakeBoost = 0
        if (pointerActive || pointerEnergy > 0.02) {
          const d = Math.hypot(c - cursorCol, (r - cursorRow) * 1.55)
          if (d < cursorRadius) {
            const influence = (1 - d / cursorRadius) ** 2
            wakeBoost = influence * (0.45 + 0.55 * pointerEnergy)
          }
        }

        // Click radial shockwave rings
        let waveBoost = 0
        for (let w = 0; w < ripples.length; w++) {
          const rp = ripples[w]
          const age = (time - rp.born) / 1000
          const radius = age * 0.72
          const dist = Math.hypot((nx - rp.x) * (width / height), ny - rp.y)
          const band = Math.abs(dist - radius)
          if (band < 0.065) {
            waveBoost = Math.max(waveBoost, (1 - band / 0.065) * Math.max(0, 1 - age / 1.45) * 0.85)
          }
        }

        // Ambient subtle coordinate field dots on empty cells when touched by cursor/wave
        if (!hasSurface) {
          const ambientTrigger = wakeBoost + waveBoost
          if (ambientTrigger < 0.14) continue
          lum = Math.min(0.75, ambientTrigger * 0.72)
          tint = waveBoost > wakeBoost ? 3 : 4
        } else {
          lum = Math.min(1, lum + wakeBoost * 0.55 + waveBoost * 0.6)
          if (wakeBoost > 0.34 || waveBoost > 0.34) tint = 4
        }

        const alpha = Math.min(1, (hasSurface ? 0.46 + 0.54 * lum : lum * 0.72) * globalFade)
        if (alpha < 0.04) continue

        let glyph: string
        if (tint === 4 && (wakeBoost > 0.26 || waveBoost > 0.28)) {
          const hash = Math.abs((c * 13 + r * 29 + timeTick) % WAKE_GLYPHS.length)
          glyph = WAKE_GLYPHS[hash]
        } else {
          const rampIdx = Math.min(RAMP.length - 1, Math.max(1, Math.floor(lum * (RAMP.length - 1))))
          glyph = RAMP[rampIdx]
        }

        ctx!.globalAlpha = alpha
        ctx!.fillStyle = colors[tint]
        ctx!.fillText(glyph, px, py)
      }
    }

    ctx!.globalAlpha = 1
  }

  function getStaticAscii(): string {
    return 'SocioSim Parametric ASCII Manifold'
  }

  return {
    setPalette,
    setForm,
    setPointer,
    nudgeOrbit,
    pulse,
    draw,
    getStaticAscii,
    dispose() {
      ripples.length = 0
    },
  }
}
