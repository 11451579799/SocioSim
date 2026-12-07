import { LineChart, ScatterChart } from 'echarts/charts'
import { GridComponent, LegendComponent, MarkLineComponent, TooltipComponent } from 'echarts/components'
import { use } from 'echarts/core'
import type { EChartsCoreOption } from 'echarts/core'
import { useMemo, useState } from 'react'
import EChart from '../components/EChart'
import { Badge, Banner, Button, Empty, Panel } from '../components/ui'
import { useChartColors } from '../lib/chart-colors'
import './BenchCompare.css'

use([LineChart, ScatterChart, GridComponent, LegendComponent, MarkLineComponent, TooltipComponent])

type CompareSubMode = 'benchmark' | 'historical'
type ScenarioKey = 'financial_crisis' | 'stagflation' | 'ai_automation' | 'noisy_fog'
type TrajectoryMetricKey =
  | 'real_gdp'
  | 'employment_pct'
  | 'cpi_pct'
  | 'shortage_pct'
  | 'policy_rate_pct'
  | 'welfare_share_pct'

interface PolicyFingerprint {
  intervention_index: number
  redistribution_index: number
  stimulus_vs_hawk_index: number
  activism_churn_index: number
}

interface LeaderboardRow {
  rank: number
  qualified?: boolean
  entry_id: string
  entry_label: string
  entry_kind?: string
  reasoning_effort?: string | null
  composite_score: number
  gdp_vs_freeze_pct: number
  emp_vs_freeze_pp: number
  inflation_vol_ann_pct: number
  mean_shortage_pct: number
  mean_stability: number
  accepted_rate_pct: number
  total_tokens?: number
  mean_latency_ms?: number
  fingerprint: PolicyFingerprint
}

interface ScenarioScoreRow {
  entry_id: string
  entry_label: string
  scenario: ScenarioKey
  seeds: number
  composite_score: number
  gdp_vs_freeze_pct: number
  emp_vs_freeze_pp: number
  cpi_peak_pct: number
  inflation_vol_ann_pct: number
  mean_shortage_pct: number
  mean_stability: number
}

interface CompactPoint {
  month: number
  real_gdp: number
  employment_pct: number
  cpi_pct: number
  shortage_pct: number
  stability: number
  policy_rate_pct: number
  welfare_share_pct: number
  event: string
  policy_changed: boolean
  reasoning_tail?: string | null
}

interface CompactTrajectory {
  entry_id: string
  entry_label: string
  scenario: ScenarioKey
  seed: number
  points: CompactPoint[]
}

interface BenchSummaryPayload {
  config?: {
    suite?: string
    warmup_months?: number
    months?: number
    decision_interval_months?: number
    seeds?: number[]
    scenarios?: ScenarioKey[]
  }
  min_qualified_accepted_rate_pct?: number
  leaderboard: LeaderboardRow[]
  scenario_scores?: ScenarioScoreRow[]
  trajectories?: CompactTrajectory[]
  total_sfc_checks?: number
  max_abs_sfc_residual_raw?: number
}

interface HistoricalQuarterRow {
  seed: number
  track: string
  quarter: string
  emp_change_pp: number
  gdp_change_pct: number
  cpi_change_pct: number
}

const SCENARIO_LABELS: Record<ScenarioKey, string> = {
  financial_crisis: '金融危局 (2008式)',
  stagflation: '能源滞胀 (1970s式)',
  ai_automation: 'AI自动化冲击',
  noisy_fog: '统计迷雾 (POMDP失真)',
}

const METRIC_OPTIONS: { key: TrajectoryMetricKey; label: string; unit: string }[] = [
  { key: 'real_gdp', label: '实际 GDP', unit: '' },
  { key: 'employment_pct', label: '就业率', unit: '%' },
  { key: 'cpi_pct', label: 'CPI 累计涨幅', unit: '%' },
  { key: 'shortage_pct', label: '短缺率', unit: '%' },
  { key: 'policy_rate_pct', label: '政策利率', unit: '%' },
  { key: 'welfare_share_pct', label: '福利转移占比', unit: '%' },
]

// Built-in sample from verified NVIDIA NIM live run (seed 42, SFC residual = 0)
const SAMPLE_BENCH_SUMMARY: BenchSummaryPayload = {
  config: {
    suite: 'reality_policy_candidate',
    warmup_months: 60,
    months: 24,
    decision_interval_months: 4,
    seeds: [42],
    scenarios: ['financial_crisis', 'stagflation'],
  },
  min_qualified_accepted_rate_pct: 80,
  total_sfc_checks: 336,
  max_abs_sfc_residual_raw: 0,
  leaderboard: [
    {
      rank: 1,
      qualified: true,
      entry_id: 'baseline_freeze',
      entry_label: '基线: 无为而治 (政策冻结)',
      entry_kind: 'baseline_freeze',
      reasoning_effort: null,
      composite_score: 0.0,
      gdp_vs_freeze_pct: 0.0,
      emp_vs_freeze_pp: 0.0,
      inflation_vol_ann_pct: 1.18,
      mean_shortage_pct: 27.09,
      mean_stability: 0.832,
      accepted_rate_pct: 100.0,
      total_tokens: 0,
      mean_latency_ms: 0,
      fingerprint: { intervention_index: 11.8, redistribution_index: 23.9, stimulus_vs_hawk_index: 0.0, activism_churn_index: 0.0 },
    },
    {
      rank: 2,
      qualified: true,
      entry_id: 'nemotron_120b_think',
      entry_label: 'Nemotron-3.5-120B (think-high)',
      entry_kind: 'live',
      reasoning_effort: 'high',
      composite_score: -0.52,
      gdp_vs_freeze_pct: 2.73,
      emp_vs_freeze_pp: 0.08,
      inflation_vol_ann_pct: 0.93,
      mean_shortage_pct: 31.52,
      mean_stability: 0.821,
      accepted_rate_pct: 80.0,
      fingerprint: { intervention_index: 15.3, redistribution_index: 26.2, stimulus_vs_hawk_index: 24.5, activism_churn_index: 1.7 },
    },
    {
      rank: 3,
      qualified: true,
      entry_id: 'baseline_taylor_fiscal',
      entry_label: '基线: 经典规则 (Taylor+财政)',
      entry_kind: 'baseline_taylor_fiscal',
      reasoning_effort: null,
      composite_score: -0.68,
      gdp_vs_freeze_pct: -0.14,
      emp_vs_freeze_pp: -0.22,
      inflation_vol_ann_pct: 1.14,
      mean_shortage_pct: 27.36,
      mean_stability: 0.833,
      accepted_rate_pct: 100.0,
      fingerprint: { intervention_index: 11.8, redistribution_index: 25.0, stimulus_vs_hawk_index: -5.8, activism_churn_index: 36.1 },
    },
    {
      rank: 4,
      qualified: true,
      entry_id: 'nemotron_120b_nothink',
      entry_label: 'Nemotron-3.5-120B (no-think)',
      entry_kind: 'live',
      reasoning_effort: 'none',
      composite_score: -1.26,
      gdp_vs_freeze_pct: 5.59,
      emp_vs_freeze_pp: -0.06,
      inflation_vol_ann_pct: 1.16,
      mean_shortage_pct: 35.65,
      mean_stability: 0.815,
      accepted_rate_pct: 100.0,
      fingerprint: { intervention_index: 11.8, redistribution_index: 32.7, stimulus_vs_hawk_index: 38.4, activism_churn_index: 2.6 },
    },
    {
      rank: 5,
      qualified: true,
      entry_id: 'baseline_ogas',
      entry_label: '基线: OGAS算法计划',
      entry_kind: 'baseline_ogas',
      reasoning_effort: null,
      composite_score: -14.57,
      gdp_vs_freeze_pct: -10.5,
      emp_vs_freeze_pp: -3.29,
      inflation_vol_ann_pct: 12.01,
      mean_shortage_pct: 16.09,
      mean_stability: 0.852,
      accepted_rate_pct: 100.0,
      fingerprint: { intervention_index: 36.1, redistribution_index: 23.9, stimulus_vs_hawk_index: 0.8, activism_churn_index: 4.8 },
    },
    {
      rank: 6,
      qualified: false,
      entry_id: 'glm_5_3_flash',
      entry_label: 'GLM-5.3-Flash',
      entry_kind: 'live',
      reasoning_effort: null,
      composite_score: 0.08,
      gdp_vs_freeze_pct: 0.71,
      emp_vs_freeze_pp: 0.07,
      inflation_vol_ann_pct: 1.17,
      mean_shortage_pct: 28.08,
      mean_stability: 0.83,
      accepted_rate_pct: 30.0,
      fingerprint: { intervention_index: 12.2, redistribution_index: 25.2, stimulus_vs_hawk_index: 9.5, activism_churn_index: 0.6 },
    },
    {
      rank: 7,
      qualified: false,
      entry_id: 'nemotron_30b_lightning',
      entry_label: 'Nemotron-3.5-30B-Lightning',
      entry_kind: 'live',
      reasoning_effort: null,
      composite_score: 0.01,
      gdp_vs_freeze_pct: 0.01,
      emp_vs_freeze_pp: 0.01,
      inflation_vol_ann_pct: 1.17,
      mean_shortage_pct: 27.11,
      mean_stability: 0.832,
      accepted_rate_pct: 50.0,
      fingerprint: { intervention_index: 12.5, redistribution_index: 24.0, stimulus_vs_hawk_index: 0.7, activism_churn_index: 0.2 },
    },
  ],
  scenario_scores: [
    { entry_id: 'nemotron_120b_think', entry_label: 'Nemotron-3.5-120B (think-high)', scenario: 'financial_crisis', seeds: 1, composite_score: 0.39, gdp_vs_freeze_pct: 2.25, emp_vs_freeze_pp: 0.2, cpi_peak_pct: 0.0, inflation_vol_ann_pct: 0.02, mean_shortage_pct: 30.27, mean_stability: 0.828 },
    { entry_id: 'baseline_freeze', entry_label: '基线: 无为而治 (政策冻结)', scenario: 'financial_crisis', seeds: 1, composite_score: 0.0, gdp_vs_freeze_pct: 0.0, emp_vs_freeze_pp: 0.0, cpi_peak_pct: 0.0, inflation_vol_ann_pct: 0.02, mean_shortage_pct: 27.47, mean_stability: 0.836 },
    { entry_id: 'nemotron_120b_nothink', entry_label: 'Nemotron-3.5-120B (no-think)', scenario: 'financial_crisis', seeds: 1, composite_score: -0.01, gdp_vs_freeze_pct: 4.7, emp_vs_freeze_pp: 0.26, cpi_peak_pct: 0.57, inflation_vol_ann_pct: 0.21, mean_shortage_pct: 33.89, mean_stability: 0.82 },
    { entry_id: 'baseline_freeze', entry_label: '基线: 无为而治 (政策冻结)', scenario: 'stagflation', seeds: 1, composite_score: 0.0, gdp_vs_freeze_pct: 0.0, emp_vs_freeze_pp: 0.0, cpi_peak_pct: 10.81, inflation_vol_ann_pct: 2.34, mean_shortage_pct: 26.7, mean_stability: 0.828 },
    { entry_id: 'baseline_taylor_fiscal', entry_label: '基线: 经典规则 (Taylor+财政)', scenario: 'stagflation', seeds: 1, composite_score: -1.36, gdp_vs_freeze_pct: -0.3, emp_vs_freeze_pp: -0.43, cpi_peak_pct: 10.79, inflation_vol_ann_pct: 2.26, mean_shortage_pct: 27.23, mean_stability: 0.83 },
    { entry_id: 'nemotron_120b_think', entry_label: 'Nemotron-3.5-120B (think-high)', scenario: 'stagflation', seeds: 1, composite_score: -1.43, gdp_vs_freeze_pct: 3.21, emp_vs_freeze_pp: -0.04, cpi_peak_pct: 14.32, inflation_vol_ann_pct: 1.84, mean_shortage_pct: 32.76, mean_stability: 0.814 },
    { entry_id: 'nemotron_120b_nothink', entry_label: 'Nemotron-3.5-120B (no-think)', scenario: 'stagflation', seeds: 1, composite_score: -2.5, gdp_vs_freeze_pct: 6.49, emp_vs_freeze_pp: -0.39, cpi_peak_pct: 15.11, inflation_vol_ann_pct: 2.11, mean_shortage_pct: 37.41, mean_stability: 0.81 },
  ],
}

// Built-in Phase A 2008 key verification snapshot (from analysis/calibration/phase_a_verification)
const SAMPLE_HISTORICAL_2008: HistoricalQuarterRow[] = [
  { seed: 0, track: 'historical', quarter: '2008Q2', emp_change_pp: 0.0, gdp_change_pct: 0.0, cpi_change_pct: 0.0 },
  { seed: 0, track: 'historical', quarter: '2008Q4', emp_change_pp: -1.5, gdp_change_pct: -2.6, cpi_change_pct: -1.1 },
  { seed: 0, track: 'historical', quarter: '2009Q2', emp_change_pp: -3.9, gdp_change_pct: -3.98, cpi_change_pct: -1.2 },
  { seed: 0, track: 'historical', quarter: '2009Q4', emp_change_pp: -4.6, gdp_change_pct: -2.8, cpi_change_pct: 0.4 },
  { seed: 0, track: 'historical', quarter: '2010Q3', emp_change_pp: -4.2, gdp_change_pct: -0.9, cpi_change_pct: 1.3 },
  { seed: 0, track: 'historical', quarter: '2011Q1', emp_change_pp: -3.7, gdp_change_pct: -0.4, cpi_change_pct: 2.6 },
  { seed: 0, track: 'historical', quarter: '2012Q4', emp_change_pp: -2.5, gdp_change_pct: 3.1, cpi_change_pct: 6.1 },
  { seed: 0, track: 'historical', quarter: '2014Q2', emp_change_pp: -0.9, gdp_change_pct: 6.8, cpi_change_pct: 8.8 },
  { seed: 42, track: 'frozen_policy', quarter: '2008Q2', emp_change_pp: 0.0, gdp_change_pct: 0.0, cpi_change_pct: 0.0 },
  { seed: 42, track: 'frozen_policy', quarter: '2008Q4', emp_change_pp: -0.9, gdp_change_pct: -3.1, cpi_change_pct: -0.02 },
  { seed: 42, track: 'frozen_policy', quarter: '2009Q2', emp_change_pp: -2.7, gdp_change_pct: -5.24, cpi_change_pct: -0.05 },
  { seed: 42, track: 'frozen_policy', quarter: '2009Q4', emp_change_pp: -3.29, gdp_change_pct: -3.8, cpi_change_pct: -0.11 },
  { seed: 42, track: 'frozen_policy', quarter: '2010Q3', emp_change_pp: -2.6, gdp_change_pct: -1.9, cpi_change_pct: -0.21 },
  { seed: 42, track: 'frozen_policy', quarter: '2011Q1', emp_change_pp: -2.1, gdp_change_pct: -1.1, cpi_change_pct: -0.26 },
  { seed: 42, track: 'frozen_policy', quarter: '2012Q4', emp_change_pp: -1.2, gdp_change_pct: 0.4, cpi_change_pct: -0.15 },
  { seed: 42, track: 'frozen_policy', quarter: '2014Q2', emp_change_pp: -0.5, gdp_change_pct: 1.2, cpi_change_pct: -0.03 },
  { seed: 42, track: 'countercyclical_fiscal', quarter: '2008Q2', emp_change_pp: 0.0, gdp_change_pct: 0.0, cpi_change_pct: 0.0 },
  { seed: 42, track: 'countercyclical_fiscal', quarter: '2008Q4', emp_change_pp: -0.8, gdp_change_pct: -2.9, cpi_change_pct: -0.01 },
  { seed: 42, track: 'countercyclical_fiscal', quarter: '2009Q2', emp_change_pp: -2.6, gdp_change_pct: -4.39, cpi_change_pct: -0.04 },
  { seed: 42, track: 'countercyclical_fiscal', quarter: '2009Q4', emp_change_pp: -3.09, gdp_change_pct: -2.4, cpi_change_pct: -0.08 },
  { seed: 42, track: 'countercyclical_fiscal', quarter: '2010Q3', emp_change_pp: -2.2, gdp_change_pct: -0.6, cpi_change_pct: -0.12 },
  { seed: 42, track: 'countercyclical_fiscal', quarter: '2011Q1', emp_change_pp: -1.8, gdp_change_pct: 0.2, cpi_change_pct: -0.10 },
  { seed: 42, track: 'countercyclical_fiscal', quarter: '2012Q4', emp_change_pp: -1.1, gdp_change_pct: 1.0, cpi_change_pct: -0.05 },
  { seed: 42, track: 'countercyclical_fiscal', quarter: '2014Q2', emp_change_pp: -0.7, gdp_change_pct: 1.5, cpi_change_pct: -0.01 },
]

const TRACK_LABELS: Record<string, string> = {
  historical: '历史真实 (BEA/BLS)',
  frozen_policy: '模型：冻结政策',
  countercyclical_fiscal: '模型：通用反周期财政稳定器',
  nfci_only: '模型：仅滞后 NFCI 金融通道',
  supply_chain_3m: '模型：3 月供应链中断通道',
  global_recession_3m: '模型：3 月全球需求衰退通道',
}

function parseHistoricalCsv(text: string): HistoricalQuarterRow[] {
  const lines = text.trim().split(/\r?\n/)
  if (lines.length < 2) return []
  const out: HistoricalQuarterRow[] = []
  for (const line of lines.slice(1)) {
    const parts = line.split(',')
    if (parts.length < 6) continue
    const seed = Number(parts[0])
    const track = parts[1].trim()
    const quarter = parts[2].trim()
    const emp_change_pp = Number(parts[3])
    const gdp_change_pct = Number(parts[4])
    const cpi_change_pct = Number(parts[5])
    if ([seed, emp_change_pp, gdp_change_pct, cpi_change_pct].every(Number.isFinite) && track && quarter) {
      out.push({ seed, track, quarter, emp_change_pp, gdp_change_pct, cpi_change_pct })
    }
  }
  return out
}

function fmtSigned(value: number, digits = 2): string {
  const fixed = value.toFixed(digits)
  return value > 0 ? `+${fixed}` : fixed
}

export default function BenchCompare() {
  const colors = useChartColors()
  const [subMode, setSubMode] = useState<CompareSubMode>('benchmark')
  const [summary, setSummary] = useState<BenchSummaryPayload>(SAMPLE_BENCH_SUMMARY)
  const [sourceLabel, setSourceLabel] = useState('内置样本 · NVIDIA NIM 实测 (seed 42)')
  const [error, setError] = useState<string>()
  const [selectedScenario, setSelectedScenario] = useState<ScenarioKey>('financial_crisis')
  const [selectedMetric, setSelectedMetric] = useState<TrajectoryMetricKey>('real_gdp')
  const [hiddenEntries, setHiddenEntries] = useState<Record<string, boolean>>({})
  const [timelineEntryId, setTimelineEntryId] = useState<string>('')

  const [histRows, setHistRows] = useState<HistoricalQuarterRow[]>(SAMPLE_HISTORICAL_2008)
  const [histSourceLabel, setHistSourceLabel] = useState('内置样本 · Phase A 2008 金融危机验证')
  const [histMetric, setHistMetric] = useState<'emp_change_pp' | 'gdp_change_pct' | 'cpi_change_pct'>('gdp_change_pct')

  const llmPalette = useMemo(
    () => [colors.accent, colors.blue, colors.positive, colors.violet, colors.negative, '#5eb8b8', '#c9789a'],
    [colors],
  )
  const palette = useMemo(
    () => [colors.accent, colors.blue, colors.positive, colors.violet, colors.secondary, colors.negative, '#5eb8b8', '#c9789a'],
    [colors],
  )

  const scenarios = useMemo<ScenarioKey[]>(() => {
    const fromConfig = summary.config?.scenarios
    if (fromConfig?.length) return fromConfig
    const set = new Set<ScenarioKey>()
    summary.scenario_scores?.forEach((r) => set.add(r.scenario))
    summary.trajectories?.forEach((t) => set.add(t.scenario))
    return set.size ? Array.from(set) : ['financial_crisis', 'stagflation']
  }, [summary])

  const activeScenario = scenarios.includes(selectedScenario) ? selectedScenario : scenarios[0]

  async function onUploadSummary(file: File | undefined) {
    if (!file) return
    setError(undefined)
    try {
      const parsed = JSON.parse(await file.text()) as BenchSummaryPayload
      if (!Array.isArray(parsed.leaderboard) || !parsed.leaderboard.length) {
        throw new Error('JSON 缺少有效的 leaderboard 字段，请选择 bench_suite 生成的 summary.json')
      }
      setSummary(parsed)
      setSourceLabel(`已导入 · ${file.name}`)
      setHiddenEntries({})
      const firstLive = parsed.leaderboard.find((r) => r.entry_kind === 'live' || !r.entry_id.startsWith('baseline_'))
      setTimelineEntryId(firstLive?.entry_id ?? parsed.leaderboard[0].entry_id)
    } catch (err) {
      setError(err instanceof Error ? err.message : '无法解析 summary.json')
    }
  }

  async function onUploadHistoricalCsv(file: File | undefined) {
    if (!file) return
    setError(undefined)
    try {
      const rows = parseHistoricalCsv(await file.text())
      if (!rows.length) {
        throw new Error('CSV 格式不匹配，请选择 phase_a_verification 生成的 quarters_2008.csv 或 quarters_2020.csv')
      }
      setHistRows(rows)
      setHistSourceLabel(`已导入 · ${file.name}`)
    } catch (err) {
      setError(err instanceof Error ? err.message : '无法解析历史验证 CSV')
    }
  }

  const quadrantOption = useMemo<EChartsCoreOption>(() => {
    let llmColorIdx = 0
    const data = summary.leaderboard.map((row) => {
      const isBaseline = row.entry_id.startsWith('baseline_')
      const isQualified = row.qualified !== false
      const color = !isQualified
        ? colors.muted
        : isBaseline
          ? colors.secondary
          : llmPalette[llmColorIdx++ % llmPalette.length]
      return {
        name: row.entry_label,
        value: [
          Number(row.fingerprint.intervention_index.toFixed(1)),
          Number(row.fingerprint.stimulus_vs_hawk_index.toFixed(1)),
          Number(row.fingerprint.redistribution_index.toFixed(1)),
          Number(row.fingerprint.activism_churn_index.toFixed(1)),
          Number(row.composite_score.toFixed(2)),
          Number(row.accepted_rate_pct.toFixed(1)),
        ],
        symbolSize: Math.max(14, Math.min(34, 12 + row.fingerprint.redistribution_index * 0.45)),
        itemStyle: {
          color,
          opacity: isQualified ? 0.92 : 0.45,
          borderColor: colors.text,
          borderWidth: isBaseline ? 1.5 : 1,
        },
        label: {
          show: true,
          position: 'top' as const,
          distance: 6,
          formatter: row.entry_label.replace('基线: ', ''),
          color: isQualified ? colors.text : colors.muted,
          fontSize: 11,
        },
      }
    })

    return {
      grid: { left: 54, right: 28, top: 28, bottom: 44 },
      tooltip: {
        trigger: 'item',
        formatter: (params: unknown) => {
          const item = params as { name: string; value: number[] }
          const [inter, stim, red, churn, score, acc] = item.value
          return [
            item.name,
            `综合分：${fmtSigned(score)}  ·  合法率：${acc}%`,
            `市场↔管制：${inter} / 100`,
            `鹰派↔刺激：${fmtSigned(stim, 1)}`,
            `资本↔再分配：${red} / 100`,
            `动作频度：${churn} / 100`,
          ].join('\n')
        },
      },
      xAxis: {
        type: 'value',
        name: '市场自由 ←→ 计划管制',
        nameLocation: 'middle',
        nameGap: 26,
        min: 0,
        max: 60,
        splitLine: { lineStyle: { color: colors.grid } },
        axisLabel: { color: colors.muted, fontSize: 11 },
      },
      yAxis: {
        type: 'value',
        name: '鹰派紧缩 ←→ 鸽派刺激',
        min: -50,
        max: 60,
        splitLine: { lineStyle: { color: colors.grid } },
        axisLabel: { color: colors.muted, fontSize: 11 },
      },
      series: [
        {
          type: 'scatter',
          data,
          labelLayout: { moveOverlap: 'shiftY' },
          markLine: {
            silent: true,
            symbol: ['none', 'none'],
            label: { show: false },
            lineStyle: { color: colors.muted, type: 'dashed', opacity: 0.45 },
            data: [{ xAxis: 20 }, { yAxis: 0 }],
          },
        },
      ],
    }
  }, [summary, colors, llmPalette])

  // Aggregate trajectories per entry_id across seeds for active scenario
  const scenarioTrajectories = useMemo(() => {
    const raw = (summary.trajectories ?? []).filter((t) => t.scenario === activeScenario)
    const grouped = new Map<string, { label: string; runs: CompactTrajectory[] }>()
    for (const traj of raw) {
      const existing = grouped.get(traj.entry_id)
      if (existing) existing.runs.push(traj)
      else grouped.set(traj.entry_id, { label: traj.entry_label, runs: [traj] })
    }
    return Array.from(grouped.entries()).map(([entry_id, { label, runs }]) => {
      const maxLen = Math.max(...runs.map((r) => r.points.length))
      const averaged = Array.from({ length: maxLen }, (_, idx) => {
        const pts = runs.map((r) => r.points[idx]).filter(Boolean)
        const avg = (read: (p: CompactPoint) => number) =>
          pts.reduce((sum, p) => sum + read(p), 0) / Math.max(1, pts.length)
        return {
          month: pts[0]?.month ?? idx + 1,
          real_gdp: avg((p) => p.real_gdp),
          employment_pct: avg((p) => p.employment_pct),
          cpi_pct: avg((p) => p.cpi_pct),
          shortage_pct: avg((p) => p.shortage_pct),
          policy_rate_pct: avg((p) => p.policy_rate_pct),
          welfare_share_pct: avg((p) => p.welfare_share_pct),
        }
      })
      return { entry_id, label, averaged, firstRun: runs[0] }
    })
  }, [summary.trajectories, activeScenario])

  const trajectoryOption = useMemo<EChartsCoreOption>(() => {
    const metricMeta = METRIC_OPTIONS.find((m) => m.key === selectedMetric) ?? METRIC_OPTIONS[0]
    const months = scenarioTrajectories[0]?.averaged.map((p) => `M${p.month}`) ?? []
    const series = scenarioTrajectories
      .filter((item) => !hiddenEntries[item.entry_id])
      .map((item, idx) => {
        const isFreeze = item.entry_id === 'baseline_freeze'
        return {
          name: item.label,
          type: 'line',
          showSymbol: false,
          smooth: false,
          lineStyle: {
            width: isFreeze ? 2 : 2.2,
            type: isFreeze ? ('dashed' as const) : ('solid' as const),
            color: isFreeze ? colors.muted : palette[idx % palette.length],
          },
          itemStyle: { color: isFreeze ? colors.muted : palette[idx % palette.length] },
          data: item.averaged.map((p) => Number(p[selectedMetric].toFixed(3))),
        }
      })
    return {
      grid: { left: 54, right: 20, top: 24, bottom: 32 },
      tooltip: { trigger: 'axis' },
      xAxis: {
        type: 'category',
        data: months,
        axisLabel: { color: colors.muted, fontSize: 11 },
        axisLine: { lineStyle: { color: colors.grid } },
      },
      yAxis: {
        type: 'value',
        name: metricMeta.unit ? `${metricMeta.label} (${metricMeta.unit})` : metricMeta.label,
        scale: true,
        splitLine: { lineStyle: { color: colors.grid } },
        axisLabel: { color: colors.muted, fontSize: 11 },
      },
      series,
    }
  }, [scenarioTrajectories, hiddenEntries, selectedMetric, colors, palette])

  const activeTimelineRun = useMemo(() => {
    if (!scenarioTrajectories.length) return undefined
    return (
      scenarioTrajectories.find((t) => t.entry_id === timelineEntryId) ??
      scenarioTrajectories.find((t) => !t.entry_id.startsWith('baseline_')) ??
      scenarioTrajectories[0]
    )
  }, [scenarioTrajectories, timelineEntryId])

  const historicalOption = useMemo<EChartsCoreOption>(() => {
    const quarters: string[] = []
    const quarterSet = new Set<string>()
    const tracks = new Map<string, Map<string, number[]>>()
    for (const row of histRows) {
      if (!quarterSet.has(row.quarter)) {
        quarterSet.add(row.quarter)
        quarters.push(row.quarter)
      }
      const byQ = tracks.get(row.track) ?? new Map<string, number[]>()
      const arr = byQ.get(row.quarter) ?? []
      arr.push(row[histMetric])
      byQ.set(row.quarter, arr)
      tracks.set(row.track, byQ)
    }

    const trackColors: Record<string, string> = {
      historical: colors.text,
      frozen_policy: colors.accent,
      countercyclical_fiscal: colors.positive,
      nfci_only: colors.accent,
      global_recession_3m: colors.blue,
      supply_chain_3m: colors.secondary,
    }

    const series = Array.from(tracks.entries()).map(([track, byQ], idx) => ({
      name: TRACK_LABELS[track] ?? track,
      type: 'line',
      showSymbol: quarters.length <= 16,
      smooth: false,
      lineStyle: {
        width: track === 'historical' ? 2.6 : 2.1,
        type: track === 'historical' ? ('solid' as const) : ('solid' as const),
        color: trackColors[track] ?? palette[idx % palette.length],
      },
      itemStyle: { color: trackColors[track] ?? palette[idx % palette.length] },
      data: quarters.map((q) => {
        const vals = byQ.get(q)
        if (!vals?.length) return null
        return Number((vals.reduce((a, b) => a + b, 0) / vals.length).toFixed(3))
      }),
    }))

    const yName =
      histMetric === 'emp_change_pp'
        ? '就业率变化 (pp)'
        : histMetric === 'gdp_change_pct'
          ? '实际 GDP 变化 (%)'
          : 'CPI 变化 (%)'

    return {
      grid: { left: 56, right: 24, top: 34, bottom: 36 },
      legend: { top: 0, textStyle: { color: colors.muted, fontSize: 11 } },
      tooltip: { trigger: 'axis' },
      xAxis: {
        type: 'category',
        data: quarters,
        axisLabel: { color: colors.muted, fontSize: 11 },
        axisLine: { lineStyle: { color: colors.grid } },
      },
      yAxis: {
        type: 'value',
        name: yName,
        splitLine: { lineStyle: { color: colors.grid } },
        axisLabel: { color: colors.muted, fontSize: 11 },
      },
      series,
    }
  }, [histRows, histMetric, colors, palette])

  const scenarioTableRows = useMemo(
    () =>
      (summary.scenario_scores ?? [])
        .filter((r) => r.scenario === activeScenario)
        .sort((a, b) => b.composite_score - a.composite_score),
    [summary.scenario_scores, activeScenario],
  )

  return (
    <div className="bench-view">
      <div className="bench-toolbar">
        <div className="bench-toolbar-left">
          <Button aria-pressed={subMode === 'benchmark'} onClick={() => setSubMode('benchmark')}>
            多模型 Benchmark 天梯与倾向
          </Button>
          <Button aria-pressed={subMode === 'historical'} onClick={() => setSubMode('historical')}>
            历史数据验证对照 (2008 / 2020)
          </Button>
        </div>

        <div className="bench-toolbar-right">
          {subMode === 'benchmark' ? (
            <>
              <label className="bench-dropzone">
                <span>导入 summary.json</span>
                <input
                  type="file"
                  accept=".json,application/json"
                  onChange={(e) => void onUploadSummary(e.currentTarget.files?.[0])}
                />
              </label>
              <Button
                onClick={() => {
                  setSummary(SAMPLE_BENCH_SUMMARY)
                  setSourceLabel('内置样本 · NVIDIA NIM 实测 (seed 42)')
                  setHiddenEntries({})
                  setError(undefined)
                }}
              >
                载入实测样本
              </Button>
            </>
          ) : (
            <>
              <label className="bench-dropzone">
                <span>导入 quarters_*.csv</span>
                <input
                  type="file"
                  accept=".csv,text/csv"
                  onChange={(e) => void onUploadHistoricalCsv(e.currentTarget.files?.[0])}
                />
              </label>
              <Button
                onClick={() => {
                  setHistRows(SAMPLE_HISTORICAL_2008)
                  setHistSourceLabel('内置样本 · Phase A 2008 金融危机验证')
                  setError(undefined)
                }}
              >
                载入 2008 验证样本
              </Button>
            </>
          )}
        </div>
      </div>

      {error && <Banner>{error}</Banner>}

      {subMode === 'benchmark' ? (
        <>
          <div className="bench-meta-strip">
            <span>
              数据源：<strong>{sourceLabel}</strong>
            </span>
            <span>
              套件：<strong>{summary.config?.suite ?? 'reality_policy_candidate'}</strong>
            </span>
            <span>
              窗口：<strong>{summary.config?.months ?? '-'} 月</strong>（每 {summary.config?.decision_interval_months ?? '-'} 月决策）
            </span>
            <span>
              严格 i128 SFC 校验：<strong>{summary.total_sfc_checks ?? '-'} 次 · 残差 {summary.max_abs_sfc_residual_raw ?? 0}</strong>
            </span>
            <span>
              完赛门槛：<strong>合法率 ≥ {summary.min_qualified_accepted_rate_pct ?? 80}%</strong>
            </span>
          </div>

          <Panel title="综合治理总榜（无为而治 = +0.00 基准分）" subtitle="正分 = 跑赢政策冻结躺平；负分 = 干预不如躺平；合法率 < 80% 记 DNF 防止靠超时躺平混高分">
            <div className="bench-table-wrap">
              <table className="bench-table">
                <thead>
                  <tr>
                    <th>#</th>
                    <th>状态</th>
                    <th>参测条目</th>
                    <th>思考等级</th>
                    <th>综合分</th>
                    <th>GDP vs 躺平</th>
                    <th>就业 vs 躺平</th>
                    <th>通胀波动</th>
                    <th>短缺率</th>
                    <th>社会稳定</th>
                    <th>合法率</th>
                  </tr>
                </thead>
                <tbody>
                  {summary.leaderboard.map((row) => {
                    const isQualified = row.qualified !== false
                    const scoreClass =
                      row.composite_score > 0.005
                        ? 'bench-score-pos'
                        : row.composite_score < -0.005
                          ? 'bench-score-neg'
                          : 'bench-score-zero'
                    return (
                      <tr key={row.entry_id} data-dnf={!isQualified}>
                        <td className="mono">{row.rank}</td>
                        <td>
                          <Badge tone={isQualified ? 'positive' : 'negative'}>
                            {isQualified ? '完赛' : 'DNF'}
                          </Badge>
                        </td>
                        <td>
                          <strong>{row.entry_label}</strong>
                        </td>
                        <td className="mono">{row.reasoning_effort ?? '-'}</td>
                        <td className={scoreClass}>{fmtSigned(row.composite_score)}</td>
                        <td>{fmtSigned(row.gdp_vs_freeze_pct)}%</td>
                        <td>{fmtSigned(row.emp_vs_freeze_pp)}pp</td>
                        <td>{row.inflation_vol_ann_pct.toFixed(2)}%</td>
                        <td>{row.mean_shortage_pct.toFixed(2)}%</td>
                        <td>{(row.mean_stability * 100).toFixed(1)}%</td>
                        <td>{row.accepted_rate_pct.toFixed(1)}%</td>
                      </tr>
                    )
                  })}
                </tbody>
              </table>
            </div>
          </Panel>

          <div className="bench-grid-2">
            <Panel
              title="模型政策倾向四象限（Policy Fingerprint）"
              subtitle="X = 市场自由↔计划管制 · Y = 鹰派紧缩↔鸽派刺激 · 气泡大小 = 再分配倾向"
            >
              <EChart option={quadrantOption} label="模型政策倾向四象限散点图" height={340} />
              <div className="bench-quadrant-legend">
                <div>
                  <strong>左上 · 市场鸽派刺激</strong>：低管制 + 降息/扩张财政
                </div>
                <div>
                  <strong>右上 · 强势干预刺激</strong>：限价/配给 + 财政扩张
                </div>
                <div>
                  <strong>左下 · 市场鹰派紧缩</strong>：低管制 + 加息/控通胀
                </div>
                <div>
                  <strong>右下 · 计划紧缩压通胀</strong>：行政管制 + 紧缩需求
                </div>
              </div>
            </Panel>

            <Panel
              title={`分场景表现拆解 · ${SCENARIO_LABELS[activeScenario] ?? activeScenario}`}
              action={
                <div className="bench-toolbar-left">
                  {scenarios.map((sc) => (
                    <Button key={sc} aria-pressed={sc === activeScenario} onClick={() => setSelectedScenario(sc)}>
                      {SCENARIO_LABELS[sc] ?? sc}
                    </Button>
                  ))}
                </div>
              }
            >
              {scenarioTableRows.length ? (
                <div className="bench-table-wrap">
                  <table className="bench-table">
                    <thead>
                      <tr>
                        <th>#</th>
                        <th>状态</th>
                        <th>参测条目</th>
                        <th>综合分</th>
                        <th>GDP差</th>
                        <th>就业差</th>
                        <th>CPI峰值</th>
                        <th>短缺率</th>
                      </tr>
                    </thead>
                    <tbody>
                      {scenarioTableRows.map((row, idx) => {
                        const lb = summary.leaderboard.find((l) => l.entry_id === row.entry_id)
                        const ok = lb?.qualified !== false
                        return (
                          <tr key={row.entry_id} data-dnf={!ok}>
                            <td className="mono">{idx + 1}</td>
                            <td>
                              <Badge tone={ok ? 'positive' : 'negative'}>{ok ? '完赛' : 'DNF'}</Badge>
                            </td>
                            <td>{row.entry_label}</td>
                            <td className={row.composite_score > 0.005 ? 'bench-score-pos' : row.composite_score < -0.005 ? 'bench-score-neg' : 'bench-score-zero'}>
                              {fmtSigned(row.composite_score)}
                            </td>
                            <td>{fmtSigned(row.gdp_vs_freeze_pct)}%</td>
                            <td>{fmtSigned(row.emp_vs_freeze_pp)}pp</td>
                            <td>{fmtSigned(row.cpi_peak_pct)}%</td>
                            <td>{row.mean_shortage_pct.toFixed(1)}%</td>
                          </tr>
                        )
                      })}
                    </tbody>
                  </table>
                </div>
              ) : (
                <Empty>当前 summary.json 不包含该场景的分项统计。</Empty>
              )}
            </Panel>
          </div>

          <Panel
            title={`多模型逐月轨迹叠加对比 · ${SCENARIO_LABELS[activeScenario] ?? activeScenario}`}
            subtitle="导入新版 bench_suite 生成的 summary.json 后自动解锁全部模型逐月曲线与推理时间轴"
            action={
              <div className="bench-toolbar-left">
                {METRIC_OPTIONS.map((m) => (
                  <Button key={m.key} aria-pressed={m.key === selectedMetric} onClick={() => setSelectedMetric(m.key)}>
                    {m.label}
                  </Button>
                ))}
              </div>
            }
          >
            {scenarioTrajectories.length ? (
              <>
                <div className="bench-pill-row">
                  {scenarioTrajectories.map((item, idx) => {
                    const active = !hiddenEntries[item.entry_id]
                    const dotColor = item.entry_id === 'baseline_freeze' ? colors.muted : palette[idx % palette.length]
                    return (
                      <button
                        key={item.entry_id}
                        type="button"
                        className="bench-toggle-chip"
                        data-active={active}
                        onClick={() =>
                          setHiddenEntries((prev) => ({ ...prev, [item.entry_id]: !prev[item.entry_id] }))
                        }
                      >
                        <span className="bench-chip-dot" style={{ backgroundColor: dotColor }} />
                        <span>{item.label}</span>
                      </button>
                    )
                  })}
                </div>
                <EChart option={trajectoryOption} label="多模型逐月宏观轨迹对比图" height={340} />
              </>
            ) : (
              <Empty>
                内置轻量样本未含逐月曲线；点击右上角「导入 summary.json」选择任意由 bench_suite 生成的 summary.json（如 target/bench-nvidia-live/summary.json）即可同屏叠加多模型逐月曲线与推理时间轴。
              </Empty>
            )}
          </Panel>

          {activeTimelineRun && (
            <Panel
              title="关键回合决策与推理时间轴"
              subtitle="直接查看模型在危局/滞胀每个决策月的动作合法性、利率与福利变动及思维链尾段"
              action={
                <div className="bench-toolbar-left">
                  {scenarioTrajectories
                    .filter((t) => !t.entry_id.startsWith('baseline_'))
                    .map((t) => (
                      <Button
                        key={t.entry_id}
                        aria-pressed={t.entry_id === activeTimelineRun.entry_id}
                        onClick={() => setTimelineEntryId(t.entry_id)}
                      >
                        {t.label}
                      </Button>
                    ))}
                </div>
              }
            >
              <div className="bench-timeline">
                {activeTimelineRun.firstRun.points
                  .filter((p) => p.event !== 'opening' && p.event !== 'between_decisions')
                  .map((pt) => (
                    <div key={pt.month} className="bench-turn-card">
                      <div className="bench-turn-head">
                        <strong className="mono">Month {pt.month}</strong>
                        <div className="bench-turn-meta">
                          <span>GDP {pt.real_gdp.toFixed(1)}</span>
                          <span>就业 {pt.employment_pct.toFixed(1)}%</span>
                          <span>CPI {fmtSigned(pt.cpi_pct)}%</span>
                          <span>利率 {pt.policy_rate_pct.toFixed(2)}%</span>
                          <span>福利 {pt.welfare_share_pct.toFixed(1)}%</span>
                          <Badge tone={pt.event === 'accepted' ? 'positive' : 'negative'}>{pt.event}</Badge>
                        </div>
                      </div>
                      {pt.reasoning_tail && <p className="bench-turn-reasoning">{pt.reasoning_tail}</p>}
                    </div>
                  ))}
              </div>
            </Panel>
          )}
        </>
      ) : (
        <>
          <div className="bench-meta-strip">
            <span>
              历史验证数据源：<strong>{histSourceLabel}</strong>
            </span>
            <span>
              原则：<strong>同一冻结物理套件零按事件重调 · 仅输入独立滞后外生指标 · 逐月 0_i128 SFC 守恒</strong>
            </span>
          </div>

          <Panel
            title="历史真实 vs 模型情景推演对照（录屏级 16:9 曲线）"
            subtitle="支持直接导入 analysis/calibration/phase_a_verification/quarters_2008.csv 或 quarters_2020.csv（自动按多种子取均值）"
            action={
              <div className="bench-toolbar-left">
                {([
                  ['gdp_change_pct', '实际 GDP 变化 (%)'],
                  ['emp_change_pp', '就业率变化 (pp)'],
                  ['cpi_change_pct', 'CPI 变化 (%)'],
                ] as const).map(([key, label]) => (
                  <Button key={key} aria-pressed={histMetric === key} onClick={() => setHistMetric(key)}>
                    {label}
                  </Button>
                ))}
              </div>
            }
          >
            <EChart option={historicalOption} label="历史真实与模型情景推演对照图" height={380} />
          </Panel>
        </>
      )}
    </div>
  )
}
