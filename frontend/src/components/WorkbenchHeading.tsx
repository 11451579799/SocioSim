import { useMemo } from 'react'
import { fmt, pct, signed } from '../lib/format'
import { useSession } from '../lib/store'
import type { Workbench } from '../lib/store'
import type { TickReport } from '../lib/types'
import { FluidSparkline } from './FluidSparkline'
import type { SparkPoint } from './FluidSparkline'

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
    text: signed(ratio, 2, '%'),
    tone: Math.abs(ratio) < 0.005 ? 'neutral' : ratio > 0 ? 'positive' : 'negative',
  }
}

function ppChange(current: number, previous: number, invertTone = false): { text: string; tone: 'positive' | 'negative' | 'neutral' } {
  const diff = (current - previous) * 100
  const tone = Math.abs(diff) < 0.005 ? 'neutral' : (diff > 0) !== invertTone ? 'positive' : 'negative'
  return { text: signed(diff, 2, 'pp'), tone }
}

const traces = {
  cockpit: { label: '实际 GDP', read: (r) => r.real_gdp, format: fmt, deltaFormat: pctChange },
  terminal: { label: 'CPI', read: (r) => r.cpi, format: (v) => fmt(v, 3), deltaFormat: pctChange },
  spatial: { label: '走廊负荷', read: (r) => r.corridor_utilization, format: pct, deltaFormat: (c, p) => ppChange(c, p, true) },
  arena: { label: '失业率', read: (r) => r.unemployment_rate, format: pct, deltaFormat: (c, p) => ppChange(c, p, true) },
  chaos: { label: '产能利用', read: (r) => r.capacity_utilization, format: pct, deltaFormat: (c, p) => ppChange(c, p, false) },
  contagion: { label: '银行 CAR', read: (r) => r.bank_car, format: pct, deltaFormat: (c, p) => ppChange(c, p, false) },
} satisfies Record<Workbench, TraceSpec>

export function WorkbenchTelemetry({ workbench }: { workbench: Workbench }) {
  const latest = useSession((state) => state.snapshot?.latest_report)
  const history = useSession((state) => state.snapshot?.report_history)
  const trace = traces[workbench]

  const reports = useMemo<SparkPoint[]>(() => {
    const out: SparkPoint[] = []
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

  const sparkStroke =
    delta?.tone === 'positive'
      ? 'var(--positive)'
      : delta?.tone === 'negative'
        ? 'var(--negative)'
        : 'var(--ink-2)'

  return (
    <div className="telemetry-capsule" aria-label={`${trace.label}实时读数`}>
      <span className="telemetry-capsule__label">{trace.label}</span>
      <strong className="telemetry-capsule__value">{trace.format(latestValue)}</strong>
      {delta && (
        <span className={`telemetry-capsule__delta${delta.tone !== 'neutral' ? ` text-${delta.tone}` : ''}`}>
          {delta.text}
        </span>
      )}
      {reports.length > 1 && (
        <FluidSparkline
          points={reports}
          width={58}
          height={16}
          padX={2}
          padY={2}
          strokeColor={sparkStroke}
          className="telemetry-capsule__spark"
        />
      )}
    </div>
  )
}
