import { ChevronDown, ChevronUp } from 'lucide-react'
import type { RefObject } from 'react'
import { Button } from './ui'
import { fmt } from '../lib/format'
import { useSession } from '../lib/store'

const WINDOW_SIZE = 36

function SeriesTrace() {
  const latest = useSession(state => state.snapshot?.latest_report)
  const history = useSession(state => state.snapshot?.report_history)
  const reports = history?.slice(-WINDOW_SIZE).filter(report => Number.isFinite(report.real_gdp)) ?? []
  const start = reports[0]
  const end = reports.at(-1)
  const values = reports.map(report => report.real_gdp)
  const low = Math.min(...values)
  const range = Math.max(...values) - low
  const ticks = (end?.tick ?? 0) - (start?.tick ?? 0)
  const points = start && ticks > 0 ? reports.map(report => {
    const x = 4 + (report.tick - start.tick) / ticks * 184
    const y = range > 0 ? 41 - (report.real_gdp - low) / range * 35 : 22
    return x.toFixed(2) + ',' + y.toFixed(2)
  }) : []

  return <div className="heading-trace" aria-label="实际 GDP 最近月报">
    <div className="heading-trace-value">
      <span>实际 GDP</span>
      <strong>{fmt(latest?.real_gdp)}</strong>
    </div>
    <div className="heading-trace-collapse">
      <div className="heading-collapse-inner">
        <div className="heading-trace-series">
          <svg viewBox="0 0 192 46" preserveAspectRatio="none" aria-hidden="true">
            <path className="trace-grid" d="M4 6H188 M4 23.5H188 M4 41H188 M4 3V44 M50 3V44 M96 3V44 M142 3V44 M188 3V44" />
            {points.length > 0 && <polyline className="trace-signal" points={points.join(' ')} />}
            {points.length > 0 && <circle className="trace-endpoint" cx="188" cy={Number(points.at(-1)?.split(',')[1])} r="2.6" />}
          </svg>
          <div className="heading-trace-period">
            <span>{start ? 'T' + start.tick : '—'}</span>
            <span>{end && end !== start ? 'T' + end.tick : ''}</span>
          </div>
        </div>
      </div>
    </div>
  </div>
}

export function WorkbenchHeading({ title, description, heading, collapsed, onToggle }: {
  title: string
  description: string
  heading: RefObject<HTMLHeadingElement | null>
  collapsed: boolean
  onToggle: () => void
}) {
  return <div className={`workbench-heading${collapsed ? ' is-collapsed' : ''}`}>
    <div className="heading-copy">
      <h1 ref={heading} tabIndex={-1}>{title}</h1>
      <div className="heading-collapse-grid">
        <div className="heading-collapse-inner">
          <p>{description}</p>
        </div>
      </div>
    </div>
    <SeriesTrace />
    <Button
      className="heading-toggle"
      variant="ghost"
      aria-expanded={!collapsed}
      aria-label={collapsed ? '展开工作台标题' : '收起工作台标题'}
      onClick={onToggle}
    >
      {collapsed ? <><ChevronDown size={14} aria-hidden /> 展开</> : <><ChevronUp size={14} aria-hidden /> 收起</>}
    </Button>
  </div>
}
