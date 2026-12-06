import { LineChart } from 'echarts/charts'
import { GridComponent, TooltipComponent } from 'echarts/components'
import { use } from 'echarts/core'
import { useState } from 'react'
import EChart from '../components/EChart'
import { Badge, Button, Empty, Metric, Panel } from '../components/ui'
import { useChartColors } from '../lib/chart-colors'
import type { ChartPalette } from '../lib/chart-colors'
import { fmt, pct } from '../lib/format'
import type { AiArenaBenchmark, ArenaResult, BenchmarkScorecard, TickReport } from '../lib/types'

use([LineChart, GridComponent, TooltipComponent])

const teams = [
  { id: 'market', name: 'Market', color: 'positive' },
  { id: 'ogas', name: 'OGAS LP', color: 'accent' },
  { id: 'angang', name: '社会民主', color: 'blue' },
] as const

const axes = [
  { label: '实际产出', field: 'mean_real_gdp', format: fmt, inverse: false },
  { label: '就业率', field: 'mean_unemployment', format: pct, inverse: true },
  { label: '供给满足率', field: 'mean_shortage_ratio', format: pct, inverse: true },
  { label: '社会稳定', field: 'mean_stability', format: pct, inverse: false },
  { label: '生态健康', field: 'ecology_health', format: pct, inverse: false },
  { label: '价格价值贴合', field: 'mean_price_value_deviation', format: pct, inverse: true },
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

const center = { x: 200, y: 117 }
function radarPoint(axis: number, scale: number) {
  const angle = axis * Math.PI / 3
  return { x: center.x + Math.sin(angle) * 83 * scale, y: center.y - Math.cos(angle) * 83 * scale }
}
function radarPath(values: readonly number[]) {
  return values.map((value, i) => {
    const { x, y } = radarPoint(i, value)
    return `${i ? 'L' : 'M'}${x.toFixed(2)} ${y.toFixed(2)}`
  }).join(' ') + ' Z'
}

function ParetoRadar({ colors, displayValues, maxGdp, competitors }: {
  colors: ChartPalette; displayValues: number[][]; maxGdp: number; competitors: ComparisonTeam[]
}) {
  const [hidden, setHidden] = useState<ReadonlySet<TeamId>>(() => new Set())
  const [isolated, setIsolated] = useState<TeamId>()
  const [highlight, setHighlight] = useState<TeamId>()
  const [pinnedAxis, setPinnedAxis] = useState(0)
  const [hoverAxis, setHoverAxis] = useState<number>()
  const axisIndex = hoverAxis ?? pinnedAxis
  const visible = (id: TeamId) => isolated ? isolated === id : !hidden.has(id)

  function toggle(id: TeamId) {
    setIsolated(undefined)
    setHidden(previous => {
      const next = new Set(previous)
      if (next.has(id)) next.delete(id)
      else if (next.size < competitors.length - 1) next.add(id)
      return next
    })
  }

  return <div className="arena-chart">
    <div className="arena-card-head"><h3>六维 Pareto 雷达</h3>
      <select aria-label="查看雷达轴数值" value={pinnedAxis} onChange={event => setPinnedAxis(Number(event.currentTarget.value))}>
        {axes.map(({ label }, index) => <option key={label} value={index}>{label}</option>)}
      </select>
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
    <svg className="pareto-radar" viewBox="0 0 400 233" aria-label="三方六维雷达图">
      {[.25, .5, .75, 1].map(level => <path key={level} className="radar-grid" d={radarPath(axes.map(() => level))} />)}
      {axes.map(({ label }, index) => {
        const end = radarPoint(index, 1)
        return <line key={label} className="radar-axis-line" data-active={axisIndex === index}
          x1={center.x} y1={center.y} x2={end.x} y2={end.y} />
      })}
      {competitors.map(({ id, color }, i) => {
        const shown = visible(id)
        const values = displayValues[i].map((value, axis) => shown ? Math.min(1, Math.max(0, axis === 0 ? value / maxGdp : value)) : 0)
        const path = radarPath(values)
        const point = radarPoint(axisIndex, values[axisIndex])
        return <g key={id} className="radar-trace" data-visible={shown} data-dim={Boolean(highlight && highlight !== id && visible(highlight))}>
          <path d={path} style={{ d: `path("${path}")`, fill: colors[color], stroke: colors[color] }} />
          <circle r="4" fill={colors[color]} style={{ cx: point.x, cy: point.y }} />
        </g>
      })}
      {axes.map(({ label }, index) => {
        const end = radarPoint(index, 1.14)
        return <g key={label} className="radar-axis-target" role="button" tabIndex={0}
          aria-label={`查看${label}`} aria-pressed={pinnedAxis === index} data-active={axisIndex === index}
          onPointerEnter={() => setHoverAxis(index)} onPointerLeave={() => setHoverAxis(undefined)}
          onFocus={() => setHoverAxis(index)} onBlur={() => setHoverAxis(undefined)}
          onClick={() => setPinnedAxis(index)} onKeyDown={event => {
            if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); setPinnedAxis(index) }
          }}>
          <line x1={center.x} y1={center.y} x2={end.x} y2={end.y} />
          <text x={end.x + (index === 0 || index === 3 ? 0 : index < 3 ? 6 : -6)}
            y={end.y + (index === 0 ? -9 : index === 3 ? 13 : 4)}
            textAnchor={index === 0 || index === 3 ? 'middle' : index < 3 ? 'start' : 'end'}>{label}</text>
        </g>
      })}
    </svg>
    <div className="radar-readout" role="status">
      <strong>{axes[axisIndex].label}</strong>
      <div className="arena-series">
        {competitors.map(({ id, name, color }, i) => visible(id) && <span key={id}><i style={{ backgroundColor: colors[color] }} />{name} <strong>{axes[axisIndex].format(displayValues[i][axisIndex])}</strong></span>)}
      </div>
    </div>
    <p className="arena-note">实际产出以本轮最高值为 1。各轴绘图区间为 0–1，详细数值保留原始尺度。</p>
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
  return <div className="arena-stack">
    <div className="arena-scorecards">
      {competitors.map(({ id, name, color, scorecard }, i) => <article key={id} style={{ borderTopColor: colors[color] }}>
        <div className="arena-card-head"><h3>{name}</h3>
          <Badge tone={scorecard.collapsed ? 'negative' : 'positive'}>{scorecard.collapsed ? '轨迹崩溃' : '推演完成'}</Badge>
        </div>
        <div className="arena-card-values">
          <Metric label="平均实际 GDP" value={fmt(scorecard.mean_real_gdp)} />
          <Metric label="价格贴合" value={pct(displayValues[i][5])} />
        </div>
      </article>)}
    </div>
    <div className="arena-charts">
      <ParetoRadar colors={colors} displayValues={displayValues} maxGdp={maxGdp} competitors={competitors} />
      <div className="arena-chart">
        <div className="arena-card-head"><h3>月度轨迹</h3>
          <select aria-label="轨迹指标" value={metricIndex} onChange={(event) => selectMetric(Number(event.currentTarget.value))}>
            {trajectoryMetrics.map(({ label }, index) => <option key={label} value={index}>{label}</option>)}
          </select>
        </div>
        <EChart label={metric.label + '三方月度轨迹'} option={trajectory} height={254} />
        <div className="arena-series">
          {competitors.map(({ id, name, color }) => <span key={id}><i style={{ backgroundColor: colors[color] }} />{name}</span>)}
          {hasTickBounds && <span className="arena-series-span">曲线区间 T{firstTick}–T{lastTick}</span>}
        </div>
      </div>
    </div>
  </div>
}

export function ArenaDiagnostics({ result }: { result?: ArenaResult }) {
  const colors = useChartColors()
  return <Panel title="控制论失效诊断" subtitle="Cybernetic Diagnosis · 严重度为 0–100%">
    {result ? <div className="arena-diagnostics">
      {failureModes.map(([id, label]) => <article key={id} className="arena-diagnosis">
        <h3>{label}</h3><p className="arena-note">{id}</p>
        {teams.map((team) => {
          const finding = result[team.id].diagnostics.find(({ mode }) => mode === id)
          return <details key={team.id}>
            <summary className="arena-diagnostic-row">
              <span>{team.name}</span>
              {finding && <meter min={0} max={1} value={finding.severity} style={{ accentColor: colors[team.color] }} aria-label={team.name + ' 严重度'} />}
              <strong>{finding ? pct(finding.severity) : '—'}</strong>
            </summary>
            {finding && <p>{finding.summary_zh}</p>}
          </details>
        })}
      </article>)}
    </div> : <Empty>运行三方竞技后查看诊断结果。</Empty>}
  </Panel>
}
