import { useEffect, useMemo, useRef, useState } from 'react'
import { fmt, pct, signed } from '../lib/format'
import type { ExogenousShock, StateSnapshotDto, TickReport } from '../lib/types'
import { FluidSparkline } from './FluidSparkline'
import type { ShockSpan, SparkPoint } from './FluidSparkline'

const SPARK_WINDOW = 36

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
    const duration = 220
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
  stroke?: string
  invertFlash?: boolean
}

const KPI_CARDS: readonly KpiCardSpec[] = [
  { id: 'gdp', label: '实际 GDP', read: (r) => r.real_gdp, format: fmt, stroke: 'var(--accent)' },
  { id: 'nominal', label: '名义增加值', read: (r) => r.nominal_gdp, format: fmt, stroke: 'var(--ink)' },
  { id: 'stability', label: '社会稳定度', read: (r) => r.politics.social_stability_index, format: pct, tone: 'positive', stroke: 'var(--positive)' },
  {
    id: 'bottleneck',
    label: '供应链瓶颈',
    read: (r) => (Number.isFinite(r.supply_chain_bottleneck) ? Math.max(0, 1 - r.supply_chain_bottleneck) : undefined),
    format: pct,
    tone: 'accent',
    stroke: 'var(--accent)',
    invertFlash: true,
  },
  { id: 'm1', label: '私营 M1', read: (r) => r.private_money_supply_m1 ?? r.money_supply_m1, format: fmt, stroke: 'var(--signal-blue)' },
]

function findShockSpans(reports: TickReport[]): ShockSpan[] {
  const spans: ShockSpan[] = []
  let active: ShockSpan | null = null
  for (let i = 0; i < reports.length; i++) {
    const shock = reports[i].active_shock as ExogenousShock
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
  scrubIndex,
  onScrub,
  shockSpans,
  detail,
  badge,
}: {
  spec: KpiCardSpec
  reports: TickReport[]
  activeReport?: TickReport
  scrubIndex: number | null
  onScrub: (index: number | null) => void
  shockSpans: ShockSpan[]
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
        const timer = window.setTimeout(() => setFlash(null), 520)
        prevTickRef.current = tick
        prevValRef.current = rawValue
        return () => window.clearTimeout(timer)
      }
    }
    prevTickRef.current = tick
    prevValRef.current = rawValue
  }, [activeReport?.tick, rawValue, scrubIndex, spec.invertFlash])

  const sparkPoints = useMemo<SparkPoint[]>(() => {
    const out: SparkPoint[] = []
    for (const r of reports) {
      const value = spec.read(r)
      if (typeof value === 'number' && Number.isFinite(value)) {
        out.push({ tick: r.tick, value })
      }
    }
    return out
  }, [reports, spec])

  return (
    <div className={`metric${flash ? ` kpi-flash--${flash}` : ''}`}>
      <div className="kpi-head">
        <div className="metric-label">{spec.label}</div>
        {badge}
      </div>
      <div className={`metric-value${spec.tone ? ` text-${spec.tone}` : ''}`}>{spec.format(displayValue)}</div>
      <div className="metric-detail">{detail}</div>
      {sparkPoints.length > 1 && (
        <FluidSparkline
          points={sparkPoints}
          width={148}
          height={26}
          strokeColor={spec.stroke}
          interactive
          scrubIndex={scrubIndex}
          onScrub={onScrub}
          shockSpans={shockSpans}
          totalCount={reports.length}
          ariaLabel={`${spec.label}近 ${reports.length} 期同步走势`}
        />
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
        scrubIndex={safeScrub}
        onScrub={setScrubIndex}
        shockSpans={shockSpans}
        badge={
          safeScrub !== null && activeReport ? (
            <span className="kpi-scrub-badge">
              T{activeReport.tick}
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
        scrubIndex={safeScrub}
        onScrub={setScrubIndex}
        shockSpans={shockSpans}
        detail={<>总产出 {fmt(activeReport?.gross_output)} · CPI {fmt(activeReport?.cpi, 3)}</>}
      />
      <KpiCard
        spec={KPI_CARDS[2]}
        reports={reports}
        activeReport={activeReport}
        scrubIndex={safeScrub}
        onScrub={setScrubIndex}
        shockSpans={shockSpans}
        detail={<>政策公信力 {pct(activeReport?.politics.policy_credibility)}</>}
      />
      <KpiCard
        spec={KPI_CARDS[3]}
        reports={reports}
        activeReport={activeReport}
        scrubIndex={safeScrub}
        onScrub={setScrubIndex}
        shockSpans={shockSpans}
        detail={<>上游就绪 {pct(activeReport?.supply_chain_bottleneck)} · 短缺率 {pct(activeReport?.shortage_ratio)}</>}
      />
      <KpiCard
        spec={KPI_CARDS[4]}
        reports={reports}
        activeReport={activeReport}
        scrubIndex={safeScrub}
        onScrub={setScrubIndex}
        shockSpans={shockSpans}
        detail={<>国库 TGA {fmt(activeReport?.treasury_tga)} · 净发债 {signed(activeReport?.net_gov_bond_issuance, 2)}</>}
      />
    </section>
  )
}
