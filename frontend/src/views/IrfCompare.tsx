import { LineChart } from 'echarts/charts'
import { GridComponent, LegendComponent, MarkAreaComponent, MarkLineComponent, TooltipComponent } from 'echarts/components'
import type { EChartsCoreOption } from 'echarts/core'
import { connect, disconnect, getInstanceByDom, use } from 'echarts/core'
import { useEffect, useMemo, useRef, useState } from 'react'
import EChart from '../components/EChart'
import { Badge, Banner, Button, Empty, Metric, Panel } from '../components/ui'
import { post } from '../lib/api'
import type { ChartPalette } from '../lib/chart-colors'
import { useChartColors } from '../lib/chart-colors'
import { fmt, signed } from '../lib/format'
import { errorMessage, useSession } from '../lib/store'
import type { IrfPoint, IrfResult, IrfSanityCheck, IrfScenario, IrfSuiteResult } from '../lib/types'
import './IrfCompare.css'

use([LineChart, GridComponent, LegendComponent, MarkAreaComponent, MarkLineComponent, TooltipComponent])

type InteractiveScenario = Exclude<IrfScenario, 'custom_policy_delta'>
type CalibrationOption = 'current' | 'us_bea_z1' | 'cn_nbs_fof'
type DisplayMode = 'delta' | 'levels'

interface ScenarioMeta {
  label: string
  defaultMagnitude: number
  step: number
  unitHint: string
}

const SCENARIO_META = {
  rate_hike: { label: '加息 +100bp', defaultMagnitude: 0.01, step: 0.0025, unitHint: '0.01 = +100bp' },
  tax_cut: { label: '减税 -3pp', defaultMagnitude: 0.03, step: 0.005, unitHint: '0.03 = -3pp' },
  fiscal_expansion: { label: '财政扩张 +2pp', defaultMagnitude: 0.02, step: 0.005, unitHint: '0.02 = +2pp' },
  transfer_expansion: { label: '转移支付 +2pp', defaultMagnitude: 0.02, step: 0.005, unitHint: '0.02 = +2pp' },
  external_demand_shock: { label: '外需冲击 -20%', defaultMagnitude: 0.2, step: 0.05, unitHint: '0.20 = -20%' },
} as const satisfies Record<InteractiveScenario, ScenarioMeta>

const SCENARIO_OPTIONS = Object.entries(SCENARIO_META) as [InteractiveScenario, ScenarioMeta][]
const HORIZON_OPTIONS = [24, 36, 60] as const
const DURATION_OPTIONS = [6, 12, 24] as const

const CALIBRATION_LABELS = {
  current: '当前沙盘',
  stylized: '风格化基准',
  us_bea_z1: '美国 BEA+Z.1',
  cn_nbs_fof: '中国 NBS+FoF',
} as const satisfies Record<string, string>

const SANITY_TONE = {
  pass: 'positive',
  warn: 'accent',
  fail: 'negative',
} as const satisfies Record<IrfSanityCheck['status'], 'positive' | 'accent' | 'negative'>

const IRF_SYNC_GROUP = 'irf-compare-grid'

function profileLabel(id: string): string {
  return Object.hasOwn(CALIBRATION_LABELS, id)
    ? CALIBRATION_LABELS[id as keyof typeof CALIBRATION_LABELS]
    : id
}

interface SeriesSpec {
  name: string
  color: string
  data: number[]
  yAxisIndex?: number
  dashed?: boolean
}

function buildIrfOption({
  points,
  shockDuration,
  colors,
  series,
  leftUnit,
  rightUnit,
  showZeroLine,
}: {
  points: IrfPoint[]
  shockDuration: number
  colors: ChartPalette
  series: SeriesSpec[]
  leftUnit: string
  rightUnit?: string
  showZeroLine: boolean
}): EChartsCoreOption {
  const categories = points.map((p) => `M${p.horizon}`)
  const shockStart = categories.at(0)
  const shockEndIndex = Math.max(0, Math.min(shockDuration - 1, categories.length - 1))
  const shockEnd = categories.at(shockEndIndex)
  const hasRightAxis = series.some((item) => item.yAxisIndex === 1)

  const axisLabel = { color: colors.muted, fontSize: 11 }
  const axisLine = { lineStyle: { color: colors.grid } }

  return {
    animation: false,
    grid: { left: 54, right: hasRightAxis ? 54 : 18, top: 34, bottom: 48 },
    legend: {
      type: 'scroll',
      bottom: 2,
      textStyle: { color: colors.text, fontSize: 11 },
      itemWidth: 14,
      itemHeight: 8,
    },
    tooltip: {
      trigger: 'axis',
      axisPointer: { type: 'cross', lineStyle: { color: colors.muted, width: 1 } },
      valueFormatter: (value: unknown) => (typeof value === 'number' ? fmt(value, 3) : '—'),
    },
    xAxis: {
      type: 'category',
      boundaryGap: false,
      data: categories,
      axisLabel,
      axisLine,
    },
    yAxis: [
      {
        type: 'value',
        name: leftUnit,
        nameTextStyle: { color: colors.muted, fontSize: 10 },
        scale: true,
        axisLabel,
        splitLine: axisLine,
      },
      ...(hasRightAxis
        ? [
            {
              type: 'value',
              name: rightUnit ?? '',
              nameTextStyle: { color: colors.muted, fontSize: 10 },
              scale: true,
              axisLabel,
              splitLine: { show: false },
            },
          ]
        : []),
    ],
    series: series.map((item, idx) => ({
      name: item.name,
      type: 'line',
      yAxisIndex: item.yAxisIndex ?? 0,
      showSymbol: false,
      smooth: false,
      lineStyle: {
        width: item.dashed ? 1.6 : 2.1,
        type: item.dashed ? 'dashed' : 'solid',
        color: item.color,
      },
      itemStyle: { color: item.color },
      data: item.data,
      ...(idx === 0
        ? {
            ...(shockStart && shockEnd && shockDuration > 0
              ? {
                  markArea: {
                    silent: true,
                    itemStyle: { color: colors.accent, opacity: 0.09 },
                    label: { color: colors.muted, fontSize: 10, position: 'insideTop', formatter: '冲击窗' },
                    data: [[{ xAxis: shockStart }, { xAxis: shockEnd }]],
                  },
                }
              : {}),
            ...(showZeroLine
              ? {
                  markLine: {
                    silent: true,
                    symbol: 'none',
                    lineStyle: { color: colors.muted, type: 'dashed', width: 1, opacity: 0.65 },
                    label: { show: false },
                    data: [{ yAxis: 0 }],
                  },
                }
              : {}),
          }
        : {}),
    })),
  }
}

export default function IrfCompare() {
  const snapshot = useSession((state) => state.snapshot)
  const busy = useSession((state) => state.busy)
  const colors = useChartColors()

  const [scenario, setScenario] = useState<InteractiveScenario>('rate_hike')
  const [horizon, setHorizon] = useState<number>(36)
  const [shockDuration, setShockDuration] = useState<number>(12)
  const [magnitude, setMagnitude] = useState<string>(String(SCENARIO_META.rate_hike.defaultMagnitude))
  const [disablePolicyLag, setDisablePolicyLag] = useState(false)
  const [calibrationBase, setCalibrationBase] = useState<CalibrationOption>('current')
  const [displayMode, setDisplayMode] = useState<DisplayMode>('delta')

  const [running, setRunning] = useState<'single' | 'suite' | null>(null)
  const [problem, setProblem] = useState<string>()
  const [singleResult, setSingleResult] = useState<IrfResult | null>(null)
  const [suiteResult, setSuiteResult] = useState<IrfSuiteResult | null>(null)
  const [selectedSuiteScenario, setSelectedSuiteScenario] = useState<IrfScenario | null>(null)

  const abortRef = useRef<AbortController | null>(null)
  const gridRef = useRef<HTMLDivElement | null>(null)

  useEffect(() => {
    return () => {
      abortRef.current?.abort()
    }
  }, [])

  const activeResult = useMemo(() => {
    if (selectedSuiteScenario && suiteResult) {
      return suiteResult.scenarios.find((item) => item.scenario === selectedSuiteScenario) ?? suiteResult.scenarios.at(0) ?? singleResult
    }
    return singleResult
  }, [selectedSuiteScenario, suiteResult, singleResult])

  useEffect(() => {
    const gridEl = gridRef.current
    if (!gridEl || !activeResult) return
    const chartHosts = gridEl.querySelectorAll<HTMLElement>('.echart')
    let hasConnected = false
    for (const host of chartHosts) {
      const instance = getInstanceByDom(host)
      if (instance) {
        instance.group = IRF_SYNC_GROUP
        hasConnected = true
      }
    }
    if (hasConnected) connect(IRF_SYNC_GROUP)
    return () => {
      disconnect(IRF_SYNC_GROUP)
    }
  }, [activeResult, displayMode])

  const parsedMagnitude = Number(magnitude)
  const magnitudeValid = Number.isFinite(parsedMagnitude) && parsedMagnitude > 0
  const scenarioMeta = SCENARIO_META[scenario]

  function handleScenarioChange(next: InteractiveScenario) {
    setScenario(next)
    setMagnitude(String(SCENARIO_META[next].defaultMagnitude))
  }

  async function runSingle() {
    if (!snapshot || !magnitudeValid) return
    abortRef.current?.abort()
    const controller = new AbortController()
    abortRef.current = controller
    setRunning('single')
    setProblem(undefined)
    try {
      const reply = await post(
        '/api/irf/run',
        {
          scenario,
          horizon_months: horizon,
          shock_duration_months: shockDuration,
          magnitude: parsedMagnitude,
          disable_policy_lag: disablePolicyLag,
          ...(calibrationBase !== 'current' ? { calibration_profile: calibrationBase } : {}),
        },
        controller.signal,
      )
      if (!controller.signal.aborted) {
        setSingleResult(reply)
        setSelectedSuiteScenario(null)
      }
    } catch (error) {
      if (!controller.signal.aborted) setProblem(errorMessage(error))
    } finally {
      if (abortRef.current === controller) setRunning(null)
    }
  }

  async function runSuite() {
    if (!snapshot) return
    abortRef.current?.abort()
    const controller = new AbortController()
    abortRef.current = controller
    setRunning('suite')
    setProblem(undefined)
    try {
      const reply = await post(
        '/api/irf/suite',
        {
          horizon_months: horizon,
          shock_duration_months: shockDuration,
          disable_policy_lag: disablePolicyLag,
          ...(calibrationBase !== 'current' ? { calibration_profile: calibrationBase } : {}),
        },
        controller.signal,
      )
      if (!controller.signal.aborted) {
        setSuiteResult(reply)
        const preferred = reply.scenarios.find((item) => item.scenario === scenario) ?? reply.scenarios.at(0)
        if (preferred) setSelectedSuiteScenario(preferred.scenario)
      }
    } catch (error) {
      if (!controller.signal.aborted) setProblem(errorMessage(error))
    } finally {
      if (abortRef.current === controller) setRunning(null)
    }
  }

  const charts = useMemo(() => {
    if (!activeResult) return null
    const { points, shock_duration_months: shockMonths } = activeResult
    const isDelta = displayMode === 'delta'

    const outputPriceOption = buildIrfOption({
      points,
      shockDuration: shockMonths,
      colors,
      leftUnit: isDelta ? '偏离 %' : '实际 GDP',
      rightUnit: isDelta ? undefined : 'CPI',
      showZeroLine: isDelta,
      series: isDelta
        ? [
            { name: '实际 GDP (%)', color: colors.accent, data: points.map((p) => p.real_gdp_pct) },
            { name: 'CPI (%)', color: colors.blue, data: points.map((p) => p.cpi_pct) },
          ]
        : [
            { name: '实际 GDP (反事实)', color: colors.accent, data: points.map((p) => p.counterfactual.real_gdp) },
            { name: '实际 GDP (基线)', color: colors.accent, dashed: true, data: points.map((p) => p.baseline.real_gdp) },
            { name: 'CPI (反事实)', color: colors.blue, yAxisIndex: 1, data: points.map((p) => p.counterfactual.cpi) },
            { name: 'CPI (基线)', color: colors.blue, yAxisIndex: 1, dashed: true, data: points.map((p) => p.baseline.cpi) },
          ],
    })

    const laborRateOption = buildIrfOption({
      points,
      shockDuration: shockMonths,
      colors,
      leftUnit: isDelta ? '百分点 pp' : '利率 / 失业 %',
      showZeroLine: isDelta,
      series: isDelta
        ? [
            { name: '失业率 (pp)', color: colors.negative, data: points.map((p) => p.unemployment_pp) },
            { name: '有效贷款利率 (pp)', color: colors.violet, data: points.map((p) => p.effective_lending_rate_pp) },
          ]
        : [
            { name: '失业率 % (反事实)', color: colors.negative, data: points.map((p) => p.counterfactual.unemployment_rate * 100) },
            { name: '失业率 % (基线)', color: colors.negative, dashed: true, data: points.map((p) => p.baseline.unemployment_rate * 100) },
            { name: '有效贷款利率 % (反事实)', color: colors.violet, data: points.map((p) => p.counterfactual.effective_lending_rate * 100) },
            { name: '有效贷款利率 % (基线)', color: colors.violet, dashed: true, data: points.map((p) => p.baseline.effective_lending_rate * 100) },
          ],
    })

    const m1TgaDebtOption = buildIrfOption({
      points,
      shockDuration: shockMonths,
      colors,
      leftUnit: isDelta ? '% / pp' : '存量金额',
      rightUnit: isDelta ? 'TGA Δ' : '国债/GDP %',
      showZeroLine: isDelta,
      series: isDelta
        ? [
            { name: '私营 M1 (%)', color: colors.positive, data: points.map((p) => p.private_m1_pct) },
            { name: '国债 / GDP (pp)', color: colors.secondary, data: points.map((p) => p.gov_debt_gdp_pp) },
            { name: '国库 TGA (Δ)', color: colors.blue, yAxisIndex: 1, data: points.map((p) => p.treasury_tga_delta) },
          ]
        : [
            { name: '私营 M1 (反事实)', color: colors.positive, data: points.map((p) => p.counterfactual.private_money_supply_m1) },
            { name: '私营 M1 (基线)', color: colors.positive, dashed: true, data: points.map((p) => p.baseline.private_money_supply_m1) },
            { name: '国库 TGA (反事实)', color: colors.blue, data: points.map((p) => p.counterfactual.treasury_tga) },
            { name: '国库 TGA (基线)', color: colors.blue, dashed: true, data: points.map((p) => p.baseline.treasury_tga) },
            { name: '国债/GDP % (反事实)', color: colors.secondary, yAxisIndex: 1, data: points.map((p) => p.counterfactual.gov_debt_to_gdp_annual * 100) },
            { name: '国债/GDP % (基线)', color: colors.secondary, yAxisIndex: 1, dashed: true, data: points.map((p) => p.baseline.gov_debt_to_gdp_annual * 100) },
          ],
    })

    const openEconOption = buildIrfOption({
      points,
      shockDuration: shockMonths,
      colors,
      leftUnit: isDelta ? '% / pp' : '贸易余额',
      rightUnit: isDelta ? '贸易余额 Δ' : '汇率',
      showZeroLine: isDelta,
      series: isDelta
        ? [
            { name: '实际汇率 (%)', color: colors.accent, data: points.map((p) => p.real_exchange_rate_pct) },
            { name: '有效进口份额 (pp)', color: colors.violet, data: points.map((p) => p.effective_import_share_pp) },
            { name: '贸易余额 (Δ)', color: colors.positive, yAxisIndex: 1, data: points.map((p) => p.trade_balance_delta) },
          ]
        : [
            { name: '贸易余额 (反事实)', color: colors.positive, data: points.map((p) => p.counterfactual.trade_balance) },
            { name: '贸易余额 (基线)', color: colors.positive, dashed: true, data: points.map((p) => p.baseline.trade_balance) },
            { name: '名义汇率 (反事实)', color: colors.accent, yAxisIndex: 1, data: points.map((p) => p.counterfactual.exchange_rate) },
            { name: '名义汇率 (基线)', color: colors.accent, yAxisIndex: 1, dashed: true, data: points.map((p) => p.baseline.exchange_rate) },
          ],
    })

    return [
      { key: 'output-price', title: '实际产出与物价', subtitle: isDelta ? 'real_gdp_pct · cpi_pct' : '基线 vs 反事实水平', option: outputPriceOption },
      { key: 'labor-rate', title: '失业率与有效贷款利率', subtitle: isDelta ? 'unemployment_pp · effective_lending_rate_pp' : '基线 vs 反事实水平', option: laborRateOption },
      { key: 'm1-tga-debt', title: '私营 M1、国库 TGA 与国债/GDP', subtitle: isDelta ? 'private_m1_pct · treasury_tga_delta · gov_debt_gdp_pp' : '基线 vs 反事实水平', option: m1TgaDebtOption },
      { key: 'open-econ', title: '开放经济闭合', subtitle: isDelta ? 'trade_balance_delta · real_exchange_rate_pct · effective_import_share_pp' : '贸易余额与名义汇率水平', option: openEconOption },
    ]
  }, [activeResult, colors, displayMode])

  const multipliers = activeResult?.multipliers
  const fiscalMultiplierLabel = multipliers
    ? multipliers.multiplier_12m != null || multipliers.multiplier_24m != null
      ? `12M ${fmt(multipliers.multiplier_12m, 2)} · 24M ${fmt(multipliers.multiplier_24m, 2)}`
      : multipliers.rate_gdp_elasticity_per_100bp != null
        ? `每100bp弹性 ${signed(multipliers.rate_gdp_elasticity_per_100bp, 2, '%')}`
        : `贸易谷底 ${fmt(multipliers.trade_balance_trough, 2)}`
    : '—'

  return (
    <div className="irf-view">
      <Panel
        title="反事实差分脉冲响应 (IRF)"
        subtitle="冻结当前沙盘或国民账户基准，对比无冲击基线与政策/外生冲击反事实轨迹，检验传递机制与 SFC 精确守恒。"
        action={
          <div className="irf-meta-badges">
            <Badge>当前世界 #{snapshot?.world_seed ?? '—'} · T{snapshot?.tick ?? '—'}</Badge>
            {activeResult && (
              <Badge tone={activeResult.exact_conservation_ok ? 'positive' : 'negative'}>
                {activeResult.exact_conservation_ok ? 'SFC 0_i128' : 'SFC 守恒失败'}
              </Badge>
            )}
          </div>
        }
      >
        <div className="irf-view">
          <div className="irf-controls-grid">
            <label className="irf-field">
              冲击情景
              <select
                aria-label="IRF 冲击情景"
                value={scenario}
                disabled={Boolean(running)}
                onChange={(event) => handleScenarioChange(event.currentTarget.value as InteractiveScenario)}
              >
                {SCENARIO_OPTIONS.map(([id, meta]) => (
                  <option key={id} value={id}>
                    {meta.label}
                  </option>
                ))}
              </select>
            </label>

            <div className="irf-field">
              <span>推演视界</span>
              <div className="irf-segment" role="group" aria-label="推演视界">
                {HORIZON_OPTIONS.map((months) => (
                  <Button
                    key={months}
                    disabled={Boolean(running)}
                    aria-pressed={horizon === months}
                    onClick={() => setHorizon(months)}
                  >
                    {months}M
                  </Button>
                ))}
              </div>
            </div>

            <div className="irf-field">
              <span>冲击窗长</span>
              <div className="irf-segment" role="group" aria-label="冲击持续月数">
                {DURATION_OPTIONS.map((months) => (
                  <Button
                    key={months}
                    disabled={Boolean(running)}
                    aria-pressed={shockDuration === months}
                    onClick={() => setShockDuration(months)}
                  >
                    {months}M
                  </Button>
                ))}
              </div>
            </div>

            <label className="irf-field">
              冲击幅度 ({scenarioMeta.unitHint})
              <input
                type="number"
                step={scenarioMeta.step}
                min={0.0001}
                value={magnitude}
                disabled={Boolean(running)}
                onChange={(event) => setMagnitude(event.currentTarget.value)}
              />
            </label>

            <div className="irf-field">
              <span>政策传导时滞</span>
              <div className="irf-segment" role="group" aria-label="政策传导时滞">
                <Button
                  disabled={Boolean(running)}
                  aria-pressed={!disablePolicyLag}
                  onClick={() => setDisablePolicyLag(false)}
                >
                  含 4 通道时滞
                </Button>
                <Button
                  disabled={Boolean(running)}
                  aria-pressed={disablePolicyLag}
                  onClick={() => setDisablePolicyLag(true)}
                >
                  即时冲击
                </Button>
              </div>
            </div>

            <label className="irf-field">
              校准基准
              <select
                aria-label="校准基准"
                value={calibrationBase}
                disabled={Boolean(running)}
                onChange={(event) => setCalibrationBase(event.currentTarget.value as CalibrationOption)}
              >
                <option value="current">当前沙盘</option>
                <option value="us_bea_z1">美国 BEA+Z.1</option>
                <option value="cn_nbs_fof">中国 NBS+FoF</option>
              </select>
            </label>

            <div className="irf-actions">
              <Button
                variant="primary"
                disabled={Boolean(running) || Boolean(busy) || !snapshot || !magnitudeValid}
                onClick={() => void runSingle()}
              >
                {running === 'single' ? '推演中…' : '运行单情景 IRF'}
              </Button>
              <Button
                disabled={Boolean(running) || Boolean(busy) || !snapshot}
                onClick={() => void runSuite()}
              >
                {running === 'suite' ? '批量推演中…' : '一键四基准矩阵'}
              </Button>
            </div>
          </div>

          {!magnitudeValid && <Banner>冲击幅度必须为大于 0 的有限数值。</Banner>}
          {problem && <Banner>{problem}</Banner>}

          {activeResult && (
            <>
              <div className="irf-toolbar">
                <div className="irf-meta-badges">
                  <Badge tone="accent">{activeResult.scenario_label_zh}</Badge>
                  <span>起点 T{activeResult.start_tick}</span>
                  <span>视界 {activeResult.horizon_months}M</span>
                  <span>冲击窗 1–{activeResult.shock_duration_months}M</span>
                  <span>基准：{profileLabel(activeResult.calibration_profile)}</span>
                  <span>{activeResult.policy_lag_active ? '含 4 通道时滞' : '即时冲击'}</span>
                </div>
                <div className="irf-segment" role="group" aria-label="图表展示模式">
                  <Button aria-pressed={displayMode === 'delta'} onClick={() => setDisplayMode('delta')}>
                    差分偏离 (Δ / %)
                  </Button>
                  <Button aria-pressed={displayMode === 'levels'} onClick={() => setDisplayMode('levels')}>
                    双轨水平 (基线 vs 反事实)
                  </Button>
                </div>
              </div>

              {multipliers && (
                <div className="irf-kpi-strip" aria-label="IRF 乘数与峰值摘要">
                  <Metric
                    label="峰值实际 GDP 偏离"
                    value={signed(multipliers.peak_real_gdp_pct, 2, '%')}
                    detail={`峰值出现在 M${multipliers.peak_real_gdp_horizon}`}
                    tone={multipliers.peak_real_gdp_pct >= 0 ? 'positive' : 'negative'}
                  />
                  <Metric
                    label="峰值失业率变动"
                    value={signed(multipliers.peak_unemployment_pp, 2, ' pp')}
                    detail={`期末 M${activeResult.points.at(-1)?.horizon ?? activeResult.horizon_months}`}
                    tone={multipliers.peak_unemployment_pp <= 0 ? 'positive' : 'negative'}
                  />
                  <Metric
                    label="峰值 CPI 偏离"
                    value={signed(multipliers.peak_cpi_pct, 2, '%')}
                    detail={`贷款利率峰值 ${signed(multipliers.peak_lending_rate_pp, 2, ' pp')}`}
                  />
                  <Metric
                    label="期末私营 M1 偏离"
                    value={signed(multipliers.end_private_m1_pct, 2, '%')}
                    detail={`国库 TGA Δ ${signed(multipliers.end_treasury_tga_delta, 2)}`}
                  />
                  <Metric
                    label="累计实际产出 Δ"
                    value={signed(multipliers.cumulative_real_gdp_delta, 2)}
                    detail={fiscalMultiplierLabel}
                    tone="accent"
                  />
                </div>
              )}

              {multipliers && multipliers.sanity_checks.length > 0 && (
                <div className="irf-sanity-strip" aria-label="经验合理性校验">
                  {multipliers.sanity_checks.map((check) => (
                    <div key={check.metric} className="irf-sanity-item">
                      <div className="irf-sanity-head">
                        <strong>{check.metric}</strong>
                        <Badge tone={SANITY_TONE[check.status]}>
                          {fmt(check.observed, 2)} · 区间 {check.expected_band}
                        </Badge>
                      </div>
                      <p className="irf-sanity-note">{check.note_zh}</p>
                    </div>
                  ))}
                </div>
              )}
            </>
          )}

          {charts ? (
            <div ref={gridRef} className="irf-chart-grid" aria-label="2×2 同步脉冲响应图">
              {charts.map((chart) => (
                <article key={chart.key} className="irf-chart-card">
                  <header className="irf-chart-card-head">
                    <h3>{chart.title}</h3>
                    <span>{chart.subtitle}</span>
                  </header>
                  <EChart option={chart.option} label={chart.title} height={272} />
                </article>
              ))}
            </div>
          ) : (
            <Empty>
              {running
                ? '正在生成无冲击基线与反事实差分轨迹…'
                : '选择冲击情景与参数后，点击「运行单情景 IRF」或「一键四基准矩阵」查看脉冲响应。'}
            </Empty>
          )}
        </div>
      </Panel>

      {suiteResult && suiteResult.scenarios.length > 0 && (
        <Panel
          title="四基准情景对照矩阵"
          subtitle={`点击任意行立即切换上方 2×2 同步脉冲响应曲线 · 基准 ${profileLabel(suiteResult.calibration_profile)} · 视界 ${suiteResult.horizon_months}M`}
        >
          <div className="irf-suite-table-wrap">
            <table className="irf-suite-table" aria-label="四基准 IRF 对照矩阵">
              <thead>
                <tr>
                  <th scope="col">情景</th>
                  <th scope="col">峰值 GDP (%)</th>
                  <th scope="col">峰值失业率 (pp)</th>
                  <th scope="col">峰值 CPI (%)</th>
                  <th scope="col">期末私营 M1 (%)</th>
                  <th scope="col">国库 TGA Δ</th>
                  <th scope="col">贸易余额谷底</th>
                  <th scope="col">经验检验 / SFC</th>
                </tr>
              </thead>
              <tbody>
                {suiteResult.scenarios.map((item) => {
                  const isActive = activeResult?.scenario === item.scenario && selectedSuiteScenario !== null
                  const passCount = item.multipliers.sanity_checks.filter((c) => c.status === 'pass').length
                  const failCount = item.multipliers.sanity_checks.filter((c) => c.status === 'fail').length
                  return (
                    <tr
                      key={item.scenario}
                      data-active={isActive || undefined}
                      tabIndex={0}
                      onClick={() => setSelectedSuiteScenario(item.scenario)}
                      onKeyDown={(event) => {
                        if (event.key === 'Enter' || event.key === ' ') {
                          event.preventDefault()
                          setSelectedSuiteScenario(item.scenario)
                        }
                      }}
                    >
                      <td>
                        <strong>{item.scenario_label_zh}</strong>
                      </td>
                      <td className="mono">
                        {signed(item.multipliers.peak_real_gdp_pct, 2, '%')} (M{item.multipliers.peak_real_gdp_horizon})
                      </td>
                      <td className="mono">{signed(item.multipliers.peak_unemployment_pp, 2, ' pp')}</td>
                      <td className="mono">{signed(item.multipliers.peak_cpi_pct, 2, '%')}</td>
                      <td className="mono">{signed(item.multipliers.end_private_m1_pct, 2, '%')}</td>
                      <td className="mono">{signed(item.multipliers.end_treasury_tga_delta, 2)}</td>
                      <td className="mono">{fmt(item.multipliers.trade_balance_trough, 2)}</td>
                      <td>
                        <div className="irf-meta-badges">
                          <Badge tone={failCount > 0 ? 'negative' : passCount === item.multipliers.sanity_checks.length ? 'positive' : 'accent'}>
                            {passCount}/{item.multipliers.sanity_checks.length} 通过
                          </Badge>
                          <Badge tone={item.exact_conservation_ok ? 'positive' : 'negative'}>
                            {item.exact_conservation_ok ? '0_i128' : '失衡'}
                          </Badge>
                        </div>
                      </td>
                    </tr>
                  )
                })}
              </tbody>
            </table>
          </div>
        </Panel>
      )}
    </div>
  )
}
