import { useEffect, useId, useMemo, useRef } from 'react'
import { useSession } from '../lib/store'
import type { ExogenousShock } from '../lib/types'

export interface SparkPoint {
  tick: number
  value: number
}

export interface ShockSpan {
  start: number
  end: number
  shock: ExogenousShock
}

function buildSmoothPath(pts: readonly [number, number][]): string {
  if (pts.length < 2) return ''
  let d = `M${pts[0][0].toFixed(2)},${pts[0][1].toFixed(2)}`
  for (let i = 0; i < pts.length - 1; i++) {
    const p0 = pts[Math.max(0, i - 1)]
    const p1 = pts[i]
    const p2 = pts[i + 1]
    const p3 = pts[Math.min(pts.length - 1, i + 2)]
    const cp1x = p1[0] + (p2[0] - p0[0]) / 6
    const cp1y = p1[1] + (p2[1] - p0[1]) / 6
    const cp2x = p2[0] - (p3[0] - p1[0]) / 6
    const cp2y = p2[1] - (p3[1] - p1[1]) / 6
    d += ` C${cp1x.toFixed(2)},${cp1y.toFixed(2)} ${cp2x.toFixed(2)},${cp2y.toFixed(2)} ${p2[0].toFixed(2)},${p2[1].toFixed(2)}`
  }
  return d
}

function buildAreaPath(linePath: string, pts: readonly [number, number][], base: number): string {
  if (!linePath || pts.length < 2) return ''
  const first = pts[0]
  const last = pts[pts.length - 1]
  return `${linePath} L${last[0].toFixed(2)},${base.toFixed(2)} L${first[0].toFixed(2)},${base.toFixed(2)} Z`
}

function projectPoints(
  points: readonly SparkPoint[],
  width: number,
  height: number,
  padX: number,
  padY: number,
): [number, number][] {
  if (!points.length) return []
  let min = Infinity
  let max = -Infinity
  for (const p of points) {
    if (p.value < min) min = p.value
    if (p.value > max) max = p.value
  }
  const span = max - min
  const innerW = width - padX * 2
  const innerH = height - padY * 2
  const count = points.length
  return points.map((p, idx) => {
    const x = count > 1 ? padX + (idx / (count - 1)) * innerW : padX + innerW / 2
    const y = span > 1e-12 ? padY + (1 - (p.value - min) / span) * innerH : padY + innerH / 2
    return [x, y]
  })
}

/**
 * Zero-re-render 60fps Fluid Animated Spline Sparkline.
 * Mutates SVG path/marker attributes directly via refs during rAF morphs
 * so playback keeps the React tree completely idle.
 */
export function FluidSparkline({
  points,
  width = 148,
  height = 26,
  padX = 3,
  padY = 3,
  className = 'kpi-sparkline',
  strokeColor = 'var(--accent)',
  interactive = false,
  scrubIndex = null,
  onScrub,
  shockSpans = [],
  ariaLabel,
  totalCount,
}: {
  points: readonly SparkPoint[]
  width?: number
  height?: number
  padX?: number
  padY?: number
  className?: string
  strokeColor?: string
  interactive?: boolean
  scrubIndex?: number | null
  onScrub?: (index: number | null) => void
  shockSpans?: readonly ShockSpan[]
  ariaLabel?: string
  totalCount?: number
}) {
  const gradId = useId().replace(/:/g, '')
  const playing = useSession((s) => s.playing)
  const speed = useSession((s) => s.speed)

  const targetPts = useMemo(
    () => projectPoints(points, width, height, padX, padY),
    [points, width, height, padX, padY],
  )

  const lineRef = useRef<SVGPathElement>(null)
  const areaRef = useRef<SVGPathElement>(null)
  const dotRef = useRef<SVGCircleElement>(null)
  const beaconRef = useRef<SVGCircleElement>(null)
  const cursorRef = useRef<SVGLineElement>(null)

  const currentPtsRef = useRef<[number, number][]>(targetPts)
  const lastTicksRef = useRef<number[]>(points.map((p) => p.tick))
  const scrubRef = useRef<number | null>(scrubIndex)
  scrubRef.current = scrubIndex

  const base = height - padY

  useEffect(() => {
    const applyGeometry = (pts: readonly [number, number][]) => {
      const lineD = buildSmoothPath(pts)
      const areaD = buildAreaPath(lineD, pts, base)
      lineRef.current?.setAttribute('d', lineD)
      areaRef.current?.setAttribute('d', areaD)
      const activeScrub = scrubRef.current
      const idx = activeScrub !== null
        ? Math.min(pts.length - 1, Math.max(0, activeScrub))
        : pts.length - 1
      const pt = pts[idx]
      if (pt) {
        const cx = pt[0].toFixed(2)
        const cy = pt[1].toFixed(2)
        dotRef.current?.setAttribute('cx', cx)
        dotRef.current?.setAttribute('cy', cy)
        beaconRef.current?.setAttribute('cx', cx)
        beaconRef.current?.setAttribute('cy', cy)
        cursorRef.current?.setAttribute('x1', cx)
        cursorRef.current?.setAttribute('x2', cx)
      }
    }

    const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches
    const prevPts = currentPtsRef.current
    const prevTicks = lastTicksRef.current
    const nextTicks = points.map((p) => p.tick)
    lastTicksRef.current = nextTicks

    if (reduced || prevPts.length < 2 || targetPts.length < 2) {
      currentPtsRef.current = targetPts
      applyGeometry(targetPts)
      return
    }

    const prevByTick = new Map<number, [number, number]>()
    for (let i = 0; i < Math.min(prevTicks.length, prevPts.length); i++) {
      prevByTick.set(prevTicks[i], prevPts[i])
    }
    const prevHead = prevPts[prevPts.length - 1]
    const prevTail = prevPts[0]
    const startPts: [number, number][] = targetPts.map((target, idx) => {
      const tick = nextTicks[idx]
      const matched = prevByTick.get(tick)
      if (matched) return matched
      if (idx === targetPts.length - 1) return prevHead
      if (idx === 0) return prevTail
      const ratio = idx / Math.max(1, targetPts.length - 1)
      const fallbackIdx = Math.min(prevPts.length - 1, Math.round(ratio * (prevPts.length - 1)))
      return prevPts[fallbackIdx] ?? target
    })

    const duration = playing
      ? Math.max(110, Math.min(540, Math.round(780 / Math.max(0.25, speed))))
      : 220
    const startedAt = performance.now()
    let frame = 0

    const step = (now: number) => {
      const t = Math.min(1, (now - startedAt) / duration)
      const eased = 1 - (1 - t) ** 3
      const framePts: [number, number][] = targetPts.map((target, i) => {
        const s = startPts[i]
        return [
          s[0] + (target[0] - s[0]) * eased,
          s[1] + (target[1] - s[1]) * eased,
        ]
      })
      currentPtsRef.current = framePts
      applyGeometry(framePts)
      if (t < 1) {
        frame = requestAnimationFrame(step)
      } else {
        currentPtsRef.current = targetPts
        applyGeometry(targetPts)
      }
    }

    frame = requestAnimationFrame(step)
    return () => cancelAnimationFrame(frame)
  }, [points, targetPts, playing, speed, base])

  const initialLine = useMemo(() => buildSmoothPath(targetPts), [targetPts])
  const initialArea = useMemo(() => buildAreaPath(initialLine, targetPts, base), [initialLine, targetPts, base])

  const count = totalCount ?? points.length
  const focusIdx = scrubIndex !== null ? Math.min(targetPts.length - 1, Math.max(0, scrubIndex)) : targetPts.length - 1
  const focusPt = targetPts[focusIdx] ?? null
  const innerW = width - padX * 2

  function updateFromPointer(clientX: number, target: SVGSVGElement) {
    if (!onScrub) return
    if (count < 2) {
      onScrub(count === 1 ? 0 : null)
      return
    }
    const rect = target.getBoundingClientRect()
    if (!rect.width) return
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width))
    onScrub(Math.round(ratio * (count - 1)))
  }

  return (
    <svg
      className={className}
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="none"
      tabIndex={interactive ? 0 : undefined}
      role={interactive ? 'slider' : undefined}
      aria-hidden={interactive ? undefined : true}
      aria-label={interactive ? ariaLabel : undefined}
      aria-valuemin={interactive ? (points[0]?.tick ?? 1) : undefined}
      aria-valuemax={interactive ? (points.at(-1)?.tick ?? 1) : undefined}
      aria-valuenow={interactive ? (points[focusIdx]?.tick ?? points.at(-1)?.tick ?? 1) : undefined}
      onPointerMove={interactive ? (e) => updateFromPointer(e.clientX, e.currentTarget) : undefined}
      onPointerLeave={interactive ? () => onScrub?.(null) : undefined}
      onBlur={interactive ? () => onScrub?.(null) : undefined}
      onKeyDown={
        interactive && onScrub
          ? (event) => {
              if (!points.length) return
              const baseIdx = scrubIndex ?? points.length - 1
              if (event.key === 'ArrowLeft') {
                event.preventDefault()
                onScrub(Math.max(0, baseIdx - 1))
              } else if (event.key === 'ArrowRight') {
                event.preventDefault()
                onScrub(Math.min(points.length - 1, baseIdx + 1))
              } else if (event.key === 'Escape') {
                onScrub(null)
              }
            }
          : undefined
      }
    >
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={strokeColor} stopOpacity="0.22" />
          <stop offset="100%" stopColor={strokeColor} stopOpacity="0" />
        </linearGradient>
      </defs>

      {shockSpans.map((span) => {
        const x1 = count > 1 ? padX + (span.start / (count - 1)) * innerW : padX
        const x2 = count > 1 ? padX + (span.end / (count - 1)) * innerW : padX + innerW
        return (
          <rect
            key={`${span.start}-${span.shock}`}
            className="kpi-shock-band"
            x={Math.max(0, x1 - 1.5)}
            y={0}
            width={Math.max(3, x2 - x1 + 3)}
            height={height}
          />
        )
      })}

      <path ref={areaRef} d={initialArea} fill={`url(#${gradId})`} />
      <path ref={lineRef} className="kpi-spark-line" d={initialLine} style={{ stroke: strokeColor }} />

      {interactive && scrubIndex !== null && focusPt && (
        <line ref={cursorRef} className="kpi-cursor" x1={focusPt[0]} y1={0} x2={focusPt[0]} y2={height} />
      )}

      {focusPt && (
        <>
          {playing && scrubIndex === null && (
            <circle
              ref={beaconRef}
              className="kpi-spark-beacon"
              cx={focusPt[0]}
              cy={focusPt[1]}
              r={4.2}
              style={{ fill: strokeColor }}
            />
          )}
          <circle
            ref={dotRef}
            className="kpi-spark-dot"
            data-scrubbing={scrubIndex !== null || undefined}
            cx={focusPt[0]}
            cy={focusPt[1]}
            r={scrubIndex !== null ? 2.5 : 1.9}
            style={scrubIndex === null ? { fill: strokeColor } : undefined}
          />
        </>
      )}
    </svg>
  )
}
