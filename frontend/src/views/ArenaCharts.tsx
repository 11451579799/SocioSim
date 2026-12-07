import { LineChart } from 'echarts/charts'
import { GridComponent, TooltipComponent } from 'echarts/components'
import { use } from 'echarts/core'
import { motion } from 'motion/react'
import { useState } from 'react'
import EChart from '../components/EChart'
import { Badge, Button, Metric } from '../components/ui'
import { useChartColors } from '../lib/chart-colors'
import type { ChartPalette } from '../lib/chart-colors'
import { fmt, pct } from '../lib/format'
import { SPRING_SNAPPY } from '../lib/morph'
import type { AiArenaBenchmark, ArenaResult, BenchmarkScorecard, TickReport } from '../lib/types'

use([LineChart, GridComponent, TooltipComponent])

const teams = [
  { id: 'market', name: 'Market', color: 'positive' },
  { id: 'ogas', name: 'OGAS LP', color: 'accent' },
  { id: 'angang', name: '社会民主', color: 'blue' },
] as const

const axes = [
  { label: '实际产出', field: 'mean_real_gdp', format: fmt, inverse: false, isPct: false },
  { label: '就业率', field: 'mean_unemployment', format: pct, inverse: true, isPct: true },
  { label: '供给满足率', field: 'mean_shortage_ratio', format: pct, inverse: true, isPct: true },
  { label: '社会稳定', field: 'mean_stability', format: pct, inverse: false, isPct: true },
  { label: '生态健康', field: 'ecology_health', format: pct, inverse: false, isPct: true },
  { label: '价格价值贴合', field: 'mean_price_value_deviation', format: pct, inverse: true, isPct: true },
] as const

const trajectoryMetrics = [
  { label: '实际 GDP', read: (r: TickReport) => r.real_gdp, format: fmt },
  { label: '短缺率', read: (r: TickReport) => r.shortage_ratio, format: pct },
  { label: '月度通胀', read: (r: TickReport) => r.inflation_monthly, format: pct },
  { label: '利润率', read: (r: TickReport) => r.marxian.general_profit_rate, format: pct },
  { label: '社会稳定', read: (r: TickReport) => r.politics.social_stability_index, format: pct },
]

const failureModes = [
  ['CobwebOverSteering', '蛛网过度转向'],
  ['NaiveGullibility', '轻信噪声'],
  ['GoodhartExploitation', '古德哈特指标套利'],
  ['InstitutionalMismatch', '制度错配'],
] as const

type TeamId = string
type TeamColorKey = 'positive' | 'accent' | 'blue'
const competitorColors: readonly TeamColorKey[] = ['blue', 'accent', 'positive']
type ComparisonTeam = {
  id: TeamId
  name: string
  color: TeamColorKey
  scorecard: BenchmarkScorecard
  reports: TickReport[]
}

const center = { x: 200, y: 124 }
const radarRadius = 86
function radarPoint(axis: number, scale: number) {
  const angle = axis * Math.PI / 3
  return {
    x: center.x + Math.sin(angle) * radarRadius * scale,
    y: center.y - Math.cos(angle) * radarRadius * scale,
  }
}
function radarPath(values: readonly number[]) {
  return values.map((value, i) => {
    const { x, y } = radarPoint(i, value)
    return `${i ? 'L' : 'M'}${x.toFixed(2)} ${y.toFixed(2)}`
  }).join(' ') + ' Z'
}

type RadarScaleMode = 'focused' | 'absolute'

interface AxisScaleBounds {
  lo: number
  hi: number
  minVal: number
  maxVal: number
  span: number
  leaderIndex: number
  tied: boolean
}

function computeAxisBounds(
  axisIndex: number,
  displayValues: number[][],
  visibleIndices: number[],
  maxGdp: number,
): AxisScaleBounds {
  const indices = visibleIndices.length > 0 ? visibleIndices : displayValues.map((_, i) => i)
  const vals = indices.map(i => displayValues[i][axisIndex])
  const minVal = Math.min(...vals)
  const maxVal = Math.max(...vals)
  const span = maxVal - minVal
  const leaderPos = vals.indexOf(maxVal)
  const leaderIndex = indices[leaderPos >= 0 ? leaderPos : 0] ?? 0
  const isPct = axes[axisIndex].isPct
  const tied = span <= (isPct ? 1e-4 : Math.max(1e-3, maxGdp * 1e-4))
  // Minimum floor prevents microscopic floating-point noise from looking like a huge gap
  const minFloor = isPct ? 0.012 : Math.max(2.0, maxGdp * 0.015)
  const effectiveSpan = Math.max(span, minFloor)
  let lo = minVal - effectiveSpan * 0.34
  let hi = maxVal + effectiveSpan * 0.16
  if (isPct) {
    lo = Math.max(0, lo)
    hi = Math.min(1, hi)
    if (hi - lo < minFloor * 0.5) {
      lo = Math.max(0, hi - minFloor)
    }
  } else {
    lo = Math.max(0, lo)
  }
  return { lo, hi, minVal, maxVal, span, leaderIndex, tied }
}

function formatAxisDelta(axisIndex: number, span: number): string {
  if (axes[axisIndex].isPct) {
    const pp = span * 100
    return pp < 0.05 ? '持平' : `Δ ${pp.toFixed(pp >= 1 ? 1 : 2)} pp`
  }
  return span < 0.05 ? '持平' : `Δ ${fmt(span, 2)}`
}

function ParetoRadar({ colors, displayValues, maxGdp, competitors }: {
  colors: ChartPalette; displayValues: number[][]; maxGdp: number; competitors: ComparisonTeam[]
}) {
  const [hidden, setHidden] = useState<ReadonlySet<TeamId>>(() => new Set())
  const [isolated, setIsolated] = useState<TeamId>()
  const [highlight, setHighlight] = useState<TeamId>()
  const [pinnedAxis, setPinnedAxis] = useState(0)
  const [hoverAxis, setHoverAxis] = useState<number>()
  const [scaleMode, setScaleMode] = useState<RadarScaleMode>('focused')
  const axisIndex = hoverAxis ?? pinnedAxis
  const visible = (id: TeamId) => isolated ? isolated === id : !hidden.has(id)
  const visibleIndices = competitors.map((c, i) => (visible(c.id) ? i : -1)).filter(i => i >= 0)

  const axisBounds = axes.map((_, idx) => computeAxisBounds(idx, displayValues, visibleIndices, maxGdp))

  function normalizeValue(value: number, axis: number): number {
    if (scaleMode === 'absolute') {
      return Math.min(1, Math.max(0, axis === 0 ? value / maxGdp : value))
    }
    const { lo, hi, tied } = axisBounds[axis]
    if (tied) return 0.72
    const denom = Math.max(1e-9, hi - lo)
    // Map into [0.22, 0.96] so trailing teams never collapse into an unreadable center pinch
    const raw = (value - lo) / denom
    return Math.min(0.96, Math.max(0.22, 0.22 + raw * 0.74))
  }

  function toggle(id: TeamId) {
    setIsolated(undefined)
    setHidden(previous => {
      const next = new Set(previous)
      if (next.has(id)) next.delete(id)
      else if (next.size < competitors.length - 1) next.add(id)
      return next
    })
  }

  const activeBounds = axisBounds[axisIndex]
  const activeAxis = axes[axisIndex]
  const rankedActive = visibleIndices
    .map(i => ({ idx: i, team: competitors[i], value: displayValues[i][axisIndex] }))
    .sort((a, b) => b.value - a.value)

  return <div className="arena-chart">
    <div className="arena-card-head">
      <h3>六维 Pareto 雷达</h3>
      <div className="radar-mode-switch" role="group" aria-label="雷达尺度模式">
        {([
          ['focused', '差距聚焦'],
          ['absolute', '绝对 0–1'],
        ] as const).map(([mode, label]) => (
          <button
            key={mode}
            type="button"
            className="radar-mode-btn"
            aria-pressed={scaleMode === mode}
            onClick={() => setScaleMode(mode)}
          >
            {scaleMode === mode && (
              <motion.span layoutId="radar-scale-bg" className="radar-mode-bg" transition={SPRING_SNAPPY} aria-hidden="true" />
            )}
            <span>{label}</span>
          </button>
        ))}
      </div>
    </div>
    <div className="radar-toggles" role="group" aria-label="雷达策略">
      {competitors.map(({ id, name, color }) => <div key={id} className="radar-team"
        onPointerEnter={() => setHighlight(id)} onPointerLeave={() => setHighlight(undefined)}
        onFocus={() => setHighlight(id)} onBlur={event => { if (!event.currentTarget.contains(event.relatedTarget)) setHighlight(undefined) }}>
        <Button variant="ghost" aria-pressed={!hidden.has(id)} onClick={() => toggle(id)}>
          <i style={{ backgroundColor: colors[color] }} />{name}
        </Button>
        <Button variant="ghost" aria-label={`仅显示 ${name}`} aria-pressed={isolated === id}
          onClick={() => setIsolated(current => current === id ? undefined : id)}>单独</Button>
      </div>)}
    </div>
    <svg className="pareto-radar" viewBox="0 0 400 250" aria-label="三方六维雷达图">
      {[0.25, 0.5, 0.75, 1].map((level, ringIdx) => (
        <path
          key={level}
          className="radar-grid"
          data-outer={ringIdx === 3 ? 'true' : undefined}
          d={radarPath(axes.map(() => level))}
        />
      ))}
      {axes.map(({ label }, index) => {
        const end = radarPoint(index, 1)
        return <line key={label} className="radar-axis-line" data-active={axisIndex === index}
          x1={center.x} y1={center.y} x2={end.x} y2={end.y} />
      })}
      {competitors.map(({ id, color }, i) => {
        const shown = visible(id)
        const values = displayValues[i].map((value, axis) => shown ? normalizeValue(value, axis) : 0)
        const path = radarPath(values)
        return (
          <g
            key={id}
            className="radar-trace"
            data-visible={shown}
            data-dim={Boolean(highlight && highlight !== id && visible(highlight))}
          >
            <path d={path} style={{ d: `path("${path}")`, fill: colors[color], stroke: colors[color] }} />
            {values.map((val, axis) => {
              const pt = radarPoint(axis, val)
              const isActive = axis === axisIndex
              return (
                <circle
                  key={axis}
                  className="radar-vertex"
                  data-active={isActive ? 'true' : undefined}
                  r={isActive ? 4.4 : 2.6}
                  fill={colors[color]}
                  style={{ cx: pt.x, cy: pt.y }}
                />
              )
            })}
          </g>
        )
      })}
      {axes.map(({ label }, index) => {
        const end = radarPoint(index, 1.13)
        const bounds = axisBounds[index]
        const anchor = index === 0 || index === 3 ? 'middle' : index < 3 ? 'start' : 'end'
        const tx = end.x + (index === 0 || index === 3 ? 0 : index < 3 ? 7 : -7)
        const ty = end.y + (index === 0 ? -12 : index === 3 ? 13 : 1)
        const deltaLabel = formatAxisDelta(index, bounds.span)
        return (
          <g
            key={label}
            className="radar-axis-target"
            role="button"
            tabIndex={0}
            aria-label={`查看${label}`}
            aria-pressed={pinnedAxis === index}
            data-active={axisIndex === index}
            onPointerEnter={() => setHoverAxis(index)}
            onPointerLeave={() => setHoverAxis(undefined)}
            onFocus={() => setHoverAxis(index)}
            onBlur={() => setHoverAxis(undefined)}
            onClick={() => setPinnedAxis(index)}
            onKeyDown={event => {
              if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); setPinnedAxis(index) }
            }}
          >
            <line x1={center.x} y1={center.y} x2={end.x} y2={end.y} />
            <text x={tx} y={ty} textAnchor={anchor}>{label}</text>
            <text
              className="radar-axis-delta"
              data-tied={bounds.tied ? 'true' : undefined}
              x={tx}
              y={ty + 12}
              textAnchor={anchor}
            >
              {deltaLabel}
            </text>
          </g>
        )
      })}
    </svg>
    <div className="radar-readout" role="status">
      <div className="radar-readout-head">
        <strong>{activeAxis.label}</strong>
        <span className="radar-range-tag">
          {scaleMode === 'focused'
            ? (activeBounds.tied
              ? '本轴无显著差异'
              : `聚焦区间 ${activeAxis.format(activeBounds.lo)} – ${activeAxis.format(activeBounds.hi)}`)
            : '绝对尺度 0–1'}
        </span>
      </div>
      <div className="radar-rank-list">
        {rankedActive.map(({ team, value }, rank) => {
          const gap = rankedActive[0] ? value - rankedActive[0].value : 0
          return (
            <span key={team.id} className="radar-rank-item" data-leader={rank === 0 && !activeBounds.tied ? 'true' : undefined}>
              <i style={{ backgroundColor: colors[team.color] }} />
              <span className="radar-rank-name">{team.name}</span>
              <strong>{activeAxis.format(value)}</strong>
              {rank > 0 && !activeBounds.tied && (
                <em className="radar-rank-gap">
                  {activeAxis.isPct ? `${(gap * 100).toFixed(2)} pp` : fmt(gap, 2)}
                </em>
              )}
            </span>
          )
        })}
      </div>
    </div>
    <div className="radar-axis-strip" role="tablist" aria-label="六维差距速览">
      {axes.map(({ label }, index) => {
        const bounds = axisBounds[index]
        const leader = competitors[bounds.leaderIndex]
        return (
          <button
            key={label}
            type="button"
            role="tab"
            aria-selected={axisIndex === index}
            className="radar-axis-chip"
            data-active={axisIndex === index ? 'true' : undefined}
            onClick={() => setPinnedAxis(index)}
            onPointerEnter={() => setHoverAxis(index)}
            onPointerLeave={() => setHoverAxis(undefined)}
          >
            <span className="radar-chip-name">{label}</span>
            <span className="radar-chip-meta">
              {!bounds.tied && leader && <i style={{ backgroundColor: colors[leader.color] }} />}
              <span>{formatAxisDelta(index, bounds.span)}</span>
            </span>
          </button>
        )
      })}
    </div>
    <p className="arena-note">
      {scaleMode === 'focused'
        ? '差距聚焦模式按各轴有效极差拉伸显示（设防噪底限，持平轴保持同环）；数值保留原始尺度，可随时切回绝对 0–1。'
        : '实际产出以本轮最高值为 1，其余五轴按 0–1 绝对尺度绘制。'}
    </p>
  </div>
}

export function ArenaCharts({ result }: { result: ArenaResult | AiArenaBenchmark }) {
  const colors = useChartColors()
  const [metricIndex, selectMetric] = useState(0)
  const metric = trajectoryMetrics[metricIndex]
  const competitors: ComparisonTeam[] = 'competitors' in result && result.competitors?.length
    ? result.competitors.map((item, idx) => ({
        id: item.id,
        name: item.name,
        color: competitorColors[idx % competitorColors.length],
        scorecard: item.scorecard,
        reports: item.reports,
      }))
    : 'ai' in result && result.ai && result.ogas && result.market
      ? [
          { id: 'ai', name: 'AI 政策', color: 'blue', scorecard: result.ai, reports: result.ai_reports ?? [] },
          { id: 'ogas', name: 'HiGHS OGAS', color: 'accent', scorecard: result.ogas, reports: result.ogas_reports ?? [] },
          { id: 'market', name: 'Market', color: 'positive', scorecard: result.market, reports: result.market_reports ?? [] },
        ]
      : teams.map(team => ({ ...team, scorecard: (result as ArenaResult)[team.id], reports: (result as ArenaResult)[`${team.id}_reports`] }))
  const maxGdp = Math.max(0, ...competitors.map(({ scorecard }) => scorecard.mean_real_gdp)) || 1
  const displayValues = competitors.map(({ scorecard }) => axes.map((axis) => {
    const value = scorecard[axis.field]
    return axis.inverse ? 1 - value : value
  }))

  let firstTick = Infinity
  let lastTick = -Infinity
  for (const { reports } of competitors) {
    if (reports.length > 0) {
      firstTick = Math.min(firstTick, reports[0].tick)
      lastTick = Math.max(lastTick, reports[reports.length - 1].tick)
    }
  }
  const hasTickBounds = Number.isFinite(firstTick) && Number.isFinite(lastTick)

  const tooltip = {
    renderMode: 'richText',
    backgroundColor: colors.background,
    borderColor: colors.grid,
    textStyle: { color: colors.text },
  }
  const trajectory = {
    animation: false,
    color: competitors.map(({ color }) => colors[color]),
    grid: { left: 72, right: 22, top: 18, bottom: 32 },
    tooltip: { ...tooltip, trigger: 'axis', valueFormatter: (value: unknown) => {
      const numeric = Array.isArray(value) ? value[1] : value
      return typeof numeric === 'number' ? metric.format(numeric) : '—'
    } },
    xAxis: {
      type: 'value',
      min: hasTickBounds ? firstTick : 'dataMin',
      max: hasTickBounds ? lastTick : 'dataMax',
      minInterval: 1,
      axisLabel: { color: colors.muted, formatter: 'T{value}' },
      axisLine: { lineStyle: { color: colors.grid } },
      splitLine: { show: false },
    },
    yAxis: {
      type: 'value',
      scale: true,
      axisLabel: { color: colors.muted, formatter: (value: number) => metric.format(value) },
      splitLine: { lineStyle: { color: colors.grid } },
    },
    series: competitors.map(({ id, name, reports }) => ({
      id, name, type: 'line', showSymbol: false, lineStyle: { width: 2.1 },
      data: reports.map((report) => [report.tick, metric.read(report)]),
    })),
  }
  const gdpValues = competitors.map(({ scorecard }) => scorecard.mean_real_gdp)
  const sortedGdp = [...gdpValues].sort((a, b) => b - a)
  const bestGdp = sortedGdp[0] ?? 0
  const runnerGdp = sortedGdp[1] ?? bestGdp
  const gdpFloor = Math.min(...gdpValues, bestGdp)
  const gdpSpan = Math.max(bestGdp - gdpFloor, bestGdp * 0.08, 1e-6)

  return <div className="arena-stack">
    <div className="arena-scorecards">
      {competitors.map(({ id, name, color, scorecard }, i) => {
        const fit = displayValues[i][5]
        const isGdpLeader = competitors.length > 1 && scorecard.mean_real_gdp === bestGdp && bestGdp - runnerGdp > 0.05
        const gdpLeadDelta = bestGdp - runnerGdp
        const gdpGap = scorecard.mean_real_gdp - bestGdp
        const gdpRatio = Math.min(1, Math.max(0.18, 0.28 + ((scorecard.mean_real_gdp - gdpFloor) / gdpSpan) * 0.72))
        const fitRatio = Math.min(1, Math.max(0.08, fit))
        return (
          <article key={id} className="arena-scorecard" data-leader={isGdpLeader || undefined}>
            <div className="arena-card-head">
              <div className="arena-team-title">
                <i className="arena-team-dot" style={{ backgroundColor: colors[color] }} aria-hidden="true" />
                <h3>{name}</h3>
              </div>
              {scorecard.collapsed ? (
                <Badge tone="negative">轨迹崩溃</Badge>
              ) : isGdpLeader ? (
                <span className="arena-leader-tag">领先 +{fmt(gdpLeadDelta)}</span>
              ) : competitors.length > 1 && gdpGap < -0.05 ? (
                <span className="arena-gap-tag">{fmt(gdpGap)}</span>
              ) : null}
            </div>
            <div className="arena-card-values">
              <div className="arena-kpi-cell">
                <Metric label="平均实际 GDP" value={fmt(scorecard.mean_real_gdp)} />
                <div className="arena-meter-track" aria-hidden="true">
                  <span
                    className="arena-meter-fill"
                    style={{ width: `${(gdpRatio * 100).toFixed(1)}%`, backgroundColor: colors[color] }}
                  />
                </div>
              </div>
              <div className="arena-kpi-cell">
                <Metric label="价格贴合" value={pct(fit)} />
                <div className="arena-meter-track" aria-hidden="true">
                  <span
                    className="arena-meter-fill"
                    style={{ width: `${(fitRatio * 100).toFixed(1)}%`, backgroundColor: colors[color], opacity: 0.72 }}
                  />
                </div>
              </div>
            </div>
          </article>
        )
      })}
    </div>
    <div className="arena-charts">
      <ParetoRadar colors={colors} displayValues={displayValues} maxGdp={maxGdp} competitors={competitors} />
      <div className="arena-chart">
        <div className="arena-card-head"><h3>月度轨迹</h3>
          <select className="arena-chart-select" aria-label="轨迹指标" value={metricIndex} onChange={(event) => selectMetric(Number(event.currentTarget.value))}>
            {trajectoryMetrics.map(({ label }, index) => <option key={label} value={index}>{label}</option>)}
          </select>
        </div>
        <EChart label={metric.label + '三方月度轨迹'} option={trajectory} height={272} />
        <div className="arena-series">
          {competitors.map(({ id, name, color }) => <span key={id}><i style={{ backgroundColor: colors[color] }} />{name}</span>)}
          {hasTickBounds && <span className="arena-series-span">曲线区间 T{firstTick}–T{lastTick}</span>}
        </div>
      </div>
    </div>
    {competitors.some(({ scorecard }) => scorecard.diagnostics && scorecard.diagnostics.length > 0) && (
      <details className="arena-diagnostics-drawer">
        <summary>
          <span>控制论失效诊断 · Cybernetic Diagnosis（严重度 0–100%）</span>
        </summary>
        <div className="arena-diagnostics">
          {failureModes.map(([id, label]) => (
            <article key={id} className="arena-diagnosis">
              <h3>{label}</h3>
              <p className="arena-note">{id}</p>
              {competitors.map((team) => {
                const finding = team.scorecard.diagnostics?.find(({ mode }) => mode === id)
                return (
                  <details key={team.id}>
                    <summary className="arena-diagnostic-row">
                      <span>{team.name}</span>
                      {finding && (
                        <meter
                          min={0}
                          max={1}
                          value={finding.severity}
                          style={{ accentColor: colors[team.color] }}
                          aria-label={team.name + ' 严重度'}
                        />
                      )}
                      <strong>{finding ? pct(finding.severity) : '—'}</strong>
                    </summary>
                    {finding && <p>{finding.summary_zh}</p>}
                  </details>
                )
              })}
            </article>
          ))}
        </div>
      </details>
    )}
  </div>
}
