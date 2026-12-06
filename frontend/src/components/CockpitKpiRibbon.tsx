import { useEffect, useMemo, useRef, useState } from 'react'
import { fmt, pct, signed } from '../lib/format'
import type { ExogenousShock, StateSnapshotDto, TickReport } from '../lib/types'

const SPARK_WINDOW = 36
const SVG_W = 148
const SVG_H = 24
const PAD_X = 3
const PAD_Y = 3

function useKineticNumber(target: number | undefined, animate: boolean) {
  const [display, setDisplay] = useState(target)
  const currentRef = useRef(target)

  useEffect(() => {
    if (
      target === undefined ||
      !Number.isFinite(target) ||
      !animate ||
      window.matchMedia('(prefers-reduced-motion: reduce)').matches ||
      currentRef.current === undefined ||
      !Number.isFinite(currentRef.current)
    ) {
      currentRef.current = target
      setDisplay(target)
      return
    }
    const start = currentRef.current
    if (Math.abs(target - start) < 1e-9) return
    const startedAt = performance.now()
    const duration = 180
    let frame = 0

    const step = (now: number) => {
      const t = Math.min(1, (now - startedAt) / duration)
      const eased = 1 - (1 - t) ** 3
      const next = start + (target - start) * eased
      currentRef.current = next
      setDisplay(next)
      if (t < 1) {
        frame = requestAnimationFrame(step)
      } else {
        currentRef.current = target
        setDisplay(target)
      }
    }

    frame = requestAnimationFrame(step)
    return () => cancelAnimationFrame(frame)
  }, [target, animate])

  return display
}

interface KpiCardSpec {
  id: string
  label: string
  read: (report: TickReport) => number | undefined
  format: (value: number | undefined) => string
  tone?: 'positive' | 'negative' | 'accent'
  invertFlash?: boolean
}

const KPI_CARDS: readonly KpiCardSpec[] = [
  { id: 'gdp', label: '实际 GDP', read: (r) => r.real_gdp, format: fmt },
  { id: 'nominal', label: '名义增加值', read: (r) => r.nominal_gdp, format: fmt },
  { id: 'stability', label: '社会稳定度', read: (r) => r.politics.social_stability_index, format: pct, tone: 'positive' },
  {
    id: 'bottleneck',
    label: '供应链瓶颈',
    read: (r) => (Number.isFinite(r.supply_chain_bottleneck) ? Math.max(0, 1 - r.supply_chain_bottleneck) : undefined),
    format: pct,
    tone: 'accent',
    invertFlash: true,
  },
  { id: 'm1', label: '私营 M1', read: (r) => r.private_money_supply_m1 ?? r.money_supply_m1, format: fmt },
]

function buildSeriesGeometry(values: (number | undefined)[]) {
  const count = values.length
  const finite = values.filter((v): v is number => typeof v === 'number' && Number.isFinite(v))
  if (!count || !finite.length) {
    return { coords: [] as ([number, number] | null)[], polyline: '', area: '' }
  }
  let min = Infinity
  let max = -Infinity
  for (const v of finite) {
    if (v < min) min = v
    if (v > max) max = v
  }
  const span = max - min
  const innerW = SVG_W - PAD_X * 2
  const innerH = SVG_H - PAD_Y * 2
  const coords: ([number, number] | null)[] = values.map((v, idx) => {
    if (typeof v !== 'number' || !Number.isFinite(v)) return null
    const x = count > 1 ? PAD_X + (idx / (count - 1)) * innerW : PAD_X + innerW / 2
    const y = span > 0 ? PAD_Y + (1 - (v - min) / span) * innerH : PAD_Y + innerH / 2
    return [x, y]
  })

  const valid = coords.filter((pt): pt is [number, number] => pt !== null)
  if (valid.length < 2) {
    return { coords, polyline: '', area: '' }
  }
  const polyline = valid.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(' ')
  const first = valid[0]
  const last = valid[valid.length - 1]
  const base = PAD_Y + innerH
  const area =
    `M${first[0].toFixed(1)},${base.toFixed(1)} ` +
    valid.map(([x, y]) => `L${x.toFixed(1)},${y.toFixed(1)}`).join(' ') +
    ` L${last[0].toFixed(1)},${base.toFixed(1)} Z`
  return { coords, polyline, area }
}

function findShockSpans(reports: TickReport[]) {
  const spans: { start: number; end: number; shock: ExogenousShock }[] = []
  let active: { start: number; end: number; shock: ExogenousShock } | null = null
  for (let i = 0; i < reports.length; i++) {
    const shock = reports[i].active_shock
    if (shock && shock !== 'None') {
      if (active && active.shock === shock) {
        active.end = i
      } else {
        if (active) spans.push(active)
        active = { start: i, end: i, shock }
      }
    } else if (active) {
      spans.push(active)
      active = null
    }
  }
  if (active) spans.push(active)
  return spans
}

function KpiCard({
  spec,
  reports,
  activeReport,
  priorReport,
  scrubIndex,
  onScrub,
  shockSpans,
  detail,
  badge,
}: {
  spec: KpiCardSpec
  reports: TickReport[]
  activeReport?: TickReport
  priorReport?: TickReport
  scrubIndex: number | null
  onScrub: (index: number | null) => void
  shockSpans: { start: number; end: number; shock: ExogenousShock }[]
  detail: React.ReactNode
  badge?: React.ReactNode
}) {
  const rawValue = activeReport ? spec.read(activeReport) : undefined
  const animated = useKineticNumber(rawValue, scrubIndex === null)
  const displayValue = scrubIndex === null ? animated : rawValue

  const prevTickRef = useRef<number | undefined>(activeReport?.tick)
  const prevValRef = useRef<number | undefined>(rawValue)
  const [flash, setFlash] = useState<'up' | 'down' | null>(null)

  useEffect(() => {
    const tick = activeReport?.tick
    if (
      scrubIndex === null &&
      tick !== undefined &&
      prevTickRef.current !== undefined &&
      tick !== prevTickRef.current &&
      rawValue !== undefined &&
      prevValRef.current !== undefined
    ) {
      const diff = rawValue - prevValRef.current
      if (Math.abs(diff) > 1e-6) {
        const up = spec.invertFlash ? diff < 0 : diff > 0
        setFlash(up ? 'up' : 'down')
        const timer = window.setTimeout(() => setFlash(null), 560)
        prevTickRef.current = tick
        prevValRef.current = rawValue
        return () => window.clearTimeout(timer)
      }
    }
    prevTickRef.current = tick
    prevValRef.current = rawValue
  }, [activeReport?.tick, rawValue, scrubIndex, spec.invertFlash])

  const seriesValues = useMemo(() => reports.map((r) => spec.read(r)), [reports, spec])
  const { coords, polyline, area } = useMemo(() => buildSeriesGeometry(seriesValues), [seriesValues])

  const focusIdx = scrubIndex !== null ? scrubIndex : Math.max(0, reports.length - 1)
  const focusPt = coords[focusIdx] ?? null
  const innerW = SVG_W - PAD_X * 2
  const count = reports.length

  function updateFromPointer(clientX: number, target: SVGSVGElement) {
    if (count < 2) {
      onScrub(count === 1 ? 0 : null)
      return
    }
    const rect = target.getBoundingClientRect()
    if (!rect.width) return
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width))
    const idx = Math.round(ratio * (count - 1))
    onScrub(idx)
  }

  const priorVal = priorReport ? spec.read(priorReport) : undefined
  const showDot = focusPt !== null && (scrubIndex !== null || priorVal !== undefined || reports.length > 0)

  return (
    <div className={`metric${flash ? ` kpi-flash--${flash}` : ''}`}>
      <div className="kpi-head">
        <div className="metric-label">{spec.label}</div>
        {badge}
      </div>
      <div className={`metric-value${spec.tone ? ` text-${spec.tone}` : ''}`}>{spec.format(displayValue)}</div>
      <div className="metric-detail">{detail}</div>
      {reports.length > 1 && (
        <svg
          className="kpi-sparkline"
          viewBox={`0 0 ${SVG_W} ${SVG_H}`}
          preserveAspectRatio="none"
          tabIndex={0}
          role="slider"
          aria-label={`${spec.label}近 ${reports.length} 期同步走势`}
          aria-valuemin={reports[0]?.tick ?? 1}
          aria-valuemax={reports.at(-1)?.tick ?? 1}
          aria-valuenow={activeReport?.tick ?? reports.at(-1)?.tick ?? 1}
          onPointerMove={(event) => updateFromPointer(event.clientX, event.currentTarget)}
          onPointerLeave={() => onScrub(null)}
          onKeyDown={(event) => {
            if (!reports.length) return
            const base = scrubIndex ?? reports.length - 1
            if (event.key === 'ArrowLeft') {
              event.preventDefault()
              onScrub(Math.max(0, base - 1))
            } else if (event.key === 'ArrowRight') {
              event.preventDefault()
              onScrub(Math.min(reports.length - 1, base + 1))
            } else if (event.key === 'Escape') {
              onScrub(null)
            }
          }}
          onBlur={() => onScrub(null)}
        >
          {shockSpans.map((span) => {
            const x1 = count > 1 ? PAD_X + (span.start / (count - 1)) * innerW : PAD_X
            const x2 = count > 1 ? PAD_X + (span.end / (count - 1)) * innerW : PAD_X + innerW
            return (
              <rect
                key={`${span.start}-${span.shock}`}
                className="kpi-shock-band"
                x={Math.max(0, x1 - 1.5)}
                y={0}
                width={Math.max(3, x2 - x1 + 3)}
                height={SVG_H}
              />
            )
          })}
          {area && <path className="kpi-spark-area" d={area} />}
          {polyline && <polyline className="kpi-spark-line" points={polyline} />}
          {scrubIndex !== null && focusPt && (
            <line className="kpi-cursor" x1={focusPt[0]} y1={0} x2={focusPt[0]} y2={SVG_H} />
          )}
          {showDot && focusPt && (
            <circle
              className="kpi-spark-dot"
              data-scrubbing={scrubIndex !== null || undefined}
              cx={focusPt[0]}
              cy={focusPt[1]}
              r={scrubIndex !== null ? 2.6 : 1.9}
            />
          )}
        </svg>
      )}
    </div>
  )
}

export function CockpitKpiRibbon({ state }: { state: StateSnapshotDto }) {
  const [scrubIndex, setScrubIndex] = useState<number | null>(null)
  const reports = useMemo(() => {
    const slice = state.report_history.slice(-SPARK_WINDOW)
    if (slice.length) return slice
    return state.latest_report ? [state.latest_report] : []
  }, [state.report_history, state.latest_report])

  const shockSpans = useMemo(() => findShockSpans(reports), [reports])

  const safeScrub = scrubIndex !== null && reports.length > 0 ? Math.min(scrubIndex, reports.length - 1) : null
  const activeReport = safeScrub !== null ? reports[safeScrub] : (state.latest_report ?? reports.at(-1))
  const priorReport =
    safeScrub !== null
      ? (safeScrub > 0 ? reports[safeScrub - 1] : undefined)
      : (reports.length >= 2 ? reports[reports.length - 2] : undefined)

  const gdpDelta =
    activeReport && priorReport?.real_gdp
      ? (activeReport.real_gdp / priorReport.real_gdp - 1) * 100
      : null

  const activeShockLabel =
    activeReport && activeReport.active_shock !== 'None'
      ? (state.shock_options.find((o) => o.id === activeReport.active_shock)?.label_zh ?? activeReport.active_shock)
      : null

  return (
    <section className="cockpit-kpis" aria-label="宏观指标">
      <KpiCard
        spec={KPI_CARDS[0]}
        reports={reports}
        activeReport={activeReport}
        priorReport={priorReport}
        scrubIndex={safeScrub}
        onScrub={setScrubIndex}
        shockSpans={shockSpans}
        badge={
          safeScrub !== null && activeReport ? (
            <span className="kpi-scrub-badge">
              回看 T{activeReport.tick}
              {activeShockLabel ? ` · ${activeShockLabel}` : ''}
            </span>
          ) : undefined
        }
        detail={
          <>
            环比{' '}
            <span className={gdpDelta == null ? '' : gdpDelta >= 0 ? 'text-positive' : 'text-negative'}>
              {signed(gdpDelta, 2, '%')}
            </span>{' '}
            · 失业率 {pct(activeReport?.unemployment_rate)}
          </>
        }
      />
      <KpiCard
        spec={KPI_CARDS[1]}
        reports={reports}
        activeReport={activeReport}
        priorReport={priorReport}
        scrubIndex={safeScrub}
        onScrub={setScrubIndex}
        shockSpans={shockSpans}
        detail={<>总产出 {fmt(activeReport?.gross_output)} · CPI {fmt(activeReport?.cpi, 3)}</>}
      />
      <KpiCard
        spec={KPI_CARDS[2]}
        reports={reports}
        activeReport={activeReport}
        priorReport={priorReport}
        scrubIndex={safeScrub}
        onScrub={setScrubIndex}
        shockSpans={shockSpans}
        detail={<>政策公信力 {pct(activeReport?.politics.policy_credibility)}</>}
      />
      <KpiCard
        spec={KPI_CARDS[3]}
        reports={reports}
        activeReport={activeReport}
        priorReport={priorReport}
        scrubIndex={safeScrub}
        onScrub={setScrubIndex}
        shockSpans={shockSpans}
        detail={<>上游就绪 {pct(activeReport?.supply_chain_bottleneck)} · 短缺率 {pct(activeReport?.shortage_ratio)}</>}
      />
      <KpiCard
        spec={KPI_CARDS[4]}
        reports={reports}
        activeReport={activeReport}
        priorReport={priorReport}
        scrubIndex={safeScrub}
        onScrub={setScrubIndex}
        shockSpans={shockSpans}
        detail={<>国库 TGA {fmt(activeReport?.treasury_tga)} · 净发债 {signed(activeReport?.net_gov_bond_issuance, 2)}</>}
      />
    </section>
  )
}
