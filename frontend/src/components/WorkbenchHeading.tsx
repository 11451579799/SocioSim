import { ChevronDown, ChevronUp } from 'lucide-react'
import { useId, useMemo } from 'react'
import type { RefObject, TransitionEventHandler } from 'react'
import { Button } from './ui'
import { fmt, pct, signed } from '../lib/format'
import { useSession } from '../lib/store'
import type { Workbench } from '../lib/store'
import type { TickReport } from '../lib/types'

const WINDOW_SIZE = 36

interface TraceSpec {
  label: string
  read: (report: TickReport) => number | undefined
  format: (value: number | undefined) => string
  deltaFormat: (current: number, previous: number) => { text: string; tone: 'positive' | 'negative' | 'neutral' }
}

function pctChange(current: number, previous: number): { text: string; tone: 'positive' | 'negative' | 'neutral' } {
  if (!Number.isFinite(previous) || Math.abs(previous) < 1e-9) return { text: '—', tone: 'neutral' }
  const ratio = (current / previous - 1) * 100
  return {
    text: `环比 ${signed(ratio, 2, '%')}`,
    tone: Math.abs(ratio) < 0.005 ? 'neutral' : ratio > 0 ? 'positive' : 'negative',
  }
}

function ppChange(current: number, previous: number, invertTone = false): { text: string; tone: 'positive' | 'negative' | 'neutral' } {
  const diff = (current - previous) * 100
  const tone = Math.abs(diff) < 0.005 ? 'neutral' : (diff > 0) !== invertTone ? 'positive' : 'negative'
  return { text: `较上月 ${signed(diff, 2, ' pp')}`, tone }
}

const traces = {
  cockpit: { label: '实际 GDP', read: (r) => r.real_gdp, format: fmt, deltaFormat: pctChange },
  terminal: { label: 'CPI 价格指数', read: (r) => r.cpi, format: (v) => fmt(v, 3), deltaFormat: pctChange },
  spatial: { label: '走廊利用率', read: (r) => r.corridor_utilization, format: pct, deltaFormat: (c, p) => ppChange(c, p, true) },
  arena: { label: '当前世界失业率', read: (r) => r.unemployment_rate, format: pct, deltaFormat: (c, p) => ppChange(c, p, true) },
  chaos: { label: '当前世界产能利用率', read: (r) => r.capacity_utilization, format: pct, deltaFormat: (c, p) => ppChange(c, p, false) },
  contagion: { label: '宏观银行资本充足率', read: (r) => r.bank_car, format: pct, deltaFormat: (c, p) => ppChange(c, p, false) },
} satisfies Record<Workbench, TraceSpec>

type Point = { tick: number; value: number }

function project(points: Point[], width: number, height: number) {
  const first = points[0]
  const last = points.at(-1)
  if (!first || !last) return []
  let low = Infinity
  let high = -Infinity
  for (const point of points) {
    if (point.value < low) low = point.value
    if (point.value > high) high = point.value
  }
  const range = high - low
  const span = last.tick - first.tick
  return points.map((point) => [
    span > 0 ? ((point.tick - first.tick) / span) * width : width,
    range > 0 ? (1 - (point.value - low) / range) * height : height / 2,
  ] as const)
}

function SeriesTrace({ workbench, collapsed }: { workbench: Workbench; collapsed: boolean }) {
  const gradientId = useId()
  const latest = useSession((state) => state.snapshot?.latest_report)
  const history = useSession((state) => state.snapshot?.report_history)
  const trace = traces[workbench]

  const reports = useMemo(() => {
    const out: Point[] = []
    const slice = history?.slice(-WINDOW_SIZE) ?? []
    for (const report of slice) {
      const value = trace.read(report)
      if (typeof value === 'number' && Number.isFinite(value)) {
        out.push({ tick: report.tick, value })
      }
    }
    return out
  }, [history, trace])

  const latestValue = latest ? trace.read(latest) : undefined
  const previousPoint = reports.length >= 2 ? reports.at(-2) : undefined
  const delta =
    typeof latestValue === 'number' && Number.isFinite(latestValue) && previousPoint
      ? trace.deltaFormat(latestValue, previousPoint.value)
      : null

  const chartWidth = 204
  const chartHeight = 36
  const padX = 4
  const padY = 6
  const points = project(reports, chartWidth, chartHeight)
  const end = points.at(-1)
  const firstTick = reports[0]?.tick
  const lastTick = reports.at(-1)?.tick
  const polylinePoints = points.map(([x, y]) => `${(x + padX).toFixed(1)},${(y + padY).toFixed(1)}`).join(' ')
  const areaPath =
    points.length > 1
      ? `M${(points[0][0] + padX).toFixed(1)},${padY + chartHeight} ` +
        points.map(([x, y]) => `L${(x + padX).toFixed(1)},${(y + padY).toFixed(1)}`).join(' ') +
        ` L${(points.at(-1)![0] + padX).toFixed(1)},${padY + chartHeight} Z`
      : ''

  return <div className="heading-trace" aria-label={`${trace.label}最近月报`}>
    <div className="heading-trace-value">
      <span className="heading-trace-label">{trace.label}</span>
      <strong>{trace.format(latestValue)}</strong>
      {delta && (
        <span className={`heading-trace-delta${delta.tone !== 'neutral' ? ` text-${delta.tone}` : ''}`}>
          {delta.text}
        </span>
      )}
    </div>
    <div className="heading-trace-collapse" aria-hidden={collapsed}>
      <div className="heading-collapse-inner">
        <div className="heading-trace-series">
          <svg viewBox="0 0 212 48" preserveAspectRatio="none" aria-hidden="true">
            <defs>
              <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor="var(--accent)" stopOpacity="0.28" />
                <stop offset="100%" stopColor="var(--accent)" stopOpacity="0.01" />
              </linearGradient>
            </defs>
            <path className="trace-grid" d="M4 6H208 M4 24H208 M4 42H208 M55 4V44 M106 4V44 M157 4V44" />
            {areaPath && <path d={areaPath} fill={`url(#${gradientId})`} />}
            {points.length > 1 && <polyline className="trace-signal" points={polylinePoints} />}
            {end && <>
              <circle className="trace-endpoint-halo" cx={end[0] + padX} cy={end[1] + padY} r="5.2" />
              <circle className="trace-endpoint" cx={end[0] + padX} cy={end[1] + padY} r="2.8" />
            </>}
          </svg>
          <div className="heading-trace-period">
            <span>{firstTick === undefined ? '等待月报' : `T${firstTick}`}</span>
            <span>{lastTick !== undefined && lastTick !== firstTick ? `T${lastTick}` : ''}</span>
          </div>
        </div>
      </div>
    </div>
  </div>
}

export function WorkbenchHeading({ workbench, title, description, heading, containerRef, collapsed, onToggle, onTransitionEnd }: {
  workbench: Workbench
  title: string
  description: string
  heading: RefObject<HTMLHeadingElement | null>
  containerRef?: RefObject<HTMLDivElement | null>
  collapsed: boolean
  onToggle: () => void
  onTransitionEnd?: TransitionEventHandler<HTMLDivElement>
}) {
  const summaryId = useId()
  return <div ref={containerRef} className={`workbench-heading${collapsed ? ' is-collapsed' : ''}`} onTransitionEnd={onTransitionEnd}>
    <div className="heading-copy">
      <h1 ref={heading} tabIndex={-1}>{title}</h1>
      <div id={summaryId} className="heading-collapse-grid" aria-hidden={collapsed}>
        <div className="heading-collapse-inner">
          <p>{description}</p>
        </div>
      </div>
    </div>
    <SeriesTrace workbench={workbench} collapsed={collapsed} />
    <Button
      className="heading-toggle"
      variant="ghost"
      aria-expanded={!collapsed}
      aria-controls={summaryId}
      aria-label={collapsed ? '展开工作台标题' : '收起工作台标题'}
      onClick={onToggle}
    >
      {collapsed ? <><ChevronDown size={14} aria-hidden /> 展开</> : <><ChevronUp size={14} aria-hidden /> 收起</>}
    </Button>
  </div>
}
