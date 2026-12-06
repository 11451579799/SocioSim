import * as Tabs from '@radix-ui/react-tabs'
import { LineChart } from 'echarts/charts'
import { use } from 'echarts/core'
import { ArrowRight, SlidersHorizontal, StepForward } from 'lucide-react'
import { useContext, useMemo, useState } from 'react'
import EChart from '../components/EChart'
import { CockpitKpiRibbon } from '../components/CockpitKpiRibbon'
import { Badge, Banner, Button, Empty, Metric, Panel, Switch } from '../components/ui'
import { useChartColors } from '../lib/chart-colors'
import { fmt, pct } from '../lib/format'
import { mutate, useSession } from '../lib/store'
import { WorkbenchNavigation } from '../lib/workbench-navigation'
import type { ExogenousShock, StateSnapshotDto, TickReport } from '../lib/types'
import PolicyDrawer, { usePolicyEdits } from './CockpitPolicy'
import { Demographics, Forensics, Ledger } from './CockpitLedger'
import { CockpitPreviews } from './CockpitPreviews'
import './Cockpit.css'

use([LineChart])

function moneyValue(raw: string | undefined) {
  return raw === undefined ? null : Number(raw) / 1_000_000
}

function tickLabel(month: TickReport) {
  return `T${month.tick}${month.active_shock === 'FinancialPanic' ? '*' : ''}`
}

function CreditTransmission({
  report,
  history,
  enabled,
  shockOptions,
}: {
  report?: TickReport | null
  history: TickReport[]
  enabled: boolean
  shockOptions: StateSnapshotDto['shock_options']
}) {
  const credit = report?.payroll_credit
  const openWorkbench = useContext(WorkbenchNavigation)
  const canAdvance = useSession(state => Boolean(state.snapshot?.ledger.exact_conservation_ok && !state.busy && !state.playing))
  const colors = useChartColors()
  const option = useMemo(() => {
    const months = history.slice(-60)
    if (!months.some(month => month.payroll_credit)) return null
    const moneySeries = [
      ['发放贷款', 'bank_originations_raw', colors.accent],
      ['偿还本金', 'bank_principal_repayments_raw', colors.blue],
      ['未支付工资', 'unfunded_payroll_raw', colors.negative],
      ['恐慌压缩的可贷额', 'panic_credit_withheld_raw', colors.secondary],
    ] as const
    const shockLabels = new Map<ExogenousShock, string>(shockOptions.map(item => [item.id, item.label_zh]))
    const shockAreas: [{ name: string; xAxis: string }, { xAxis: string }][] = []
    let span: { shock: ExogenousShock; start: string; end: string } | null = null
    for (const month of months) {
      const label = tickLabel(month)
      if (month.active_shock !== 'None') {
        if (span && span.shock === month.active_shock) {
          span.end = label
        } else {
          if (span) shockAreas.push([{ name: shockLabels.get(span.shock) ?? span.shock, xAxis: span.start }, { xAxis: span.end }])
          span = { shock: month.active_shock, start: label, end: label }
        }
      } else if (span) {
        shockAreas.push([{ name: shockLabels.get(span.shock) ?? span.shock, xAxis: span.start }, { xAxis: span.end }])
        span = null
      }
    }
    if (span) shockAreas.push([{ name: shockLabels.get(span.shock) ?? span.shock, xAxis: span.start }, { xAxis: span.end }])

    const axisLabel = { color: colors.muted, fontSize: 11 }
    const axisLine = { lineStyle: { color: colors.grid } }
    return {
      legend: { type: 'scroll', bottom: 2, textStyle: { color: colors.text, fontSize: 12 } },
      grid: { left: 60, right: 56, top: 34, bottom: 56 },
      tooltip: { trigger: 'axis' },
      xAxis: {
        type: 'category',
        axisLabel,
        axisLine,
        data: months.map(tickLabel),
      },
      yAxis: [
        { type: 'value', name: '模型货币单位', nameTextStyle: { color: colors.muted, fontSize: 11 }, min: 0, axisLabel, splitLine: axisLine },
        { type: 'value', name: '失业率', nameTextStyle: { color: colors.muted, fontSize: 11 }, min: 0,
          axisLabel: { ...axisLabel, formatter: '{value}%' }, splitLine: { show: false } },
      ],
      series: [
        ...moneySeries.map(([name, field, color], index) => ({
          name, type: 'line', showSymbol: false, lineStyle: { width: 2, color }, itemStyle: { color },
          data: months.map(month => moneyValue(month.payroll_credit?.[field])),
          ...(index === 0 && shockAreas.length
            ? {
                markArea: {
                  silent: true,
                  itemStyle: { color: colors.negative, opacity: 0.08 },
                  label: { color: colors.muted, fontSize: 10, position: 'insideTop', distance: 6 },
                  data: shockAreas,
                },
              }
            : {}),
        })),
        {
          name: '失业率 (%)', type: 'line', yAxisIndex: 1, showSymbol: false,
          lineStyle: { width: 1.8, type: 'dashed', color: colors.violet }, itemStyle: { color: colors.violet },
          data: months.map(month => month.unemployment_rate * 100),
        },
      ],
    }
  }, [colors, history, shockOptions])

  return <Panel
    title="信贷与就业传导"
    className="cockpit-credit"
    subtitle="近 60 期银行贷款发放、本金实还与工资资金缺口。时间轴带 * 的月份发生了金融恐慌。"
    action={<Badge tone={enabled ? (credit ? 'positive' : 'accent') : 'neutral'}>
      {enabled ? (credit ? '资产与资本授信运行中' : '已启用 · 待下期结算') : '常规工资授信'}
    </Badge>}
  >
    {credit && <div className="cockpit-credit-kpis">
      <Metric label="当月发放贷款" value={fmt(moneyValue(credit.bank_originations_raw))}
        detail={<>工资融资 {fmt(moneyValue(credit.bank_payroll_originations_raw))}</>} />
      <Metric label="当月实还本金" value={fmt(moneyValue(credit.bank_principal_repayments_raw))} />
      <Metric label="工资资金缺口" value={fmt(moneyValue(credit.unfunded_payroll_raw))}
        tone={(moneyValue(credit.unfunded_payroll_raw) ?? 0) > 0 ? 'negative' : undefined}
        detail={<>工资融资需求 {fmt(moneyValue(credit.payroll_credit_demand_raw))}</>} />
      <Metric label="因工资未结算削减的用工" value={fmt(credit.payroll_rationed_labor)}
        detail={<>模型劳动单位 · 总失业率 {pct(report?.unemployment_rate)}</>} />
    </div>}
    {option && <EChart option={option} height={248} label="近 60 期银行贷款发放、本金实还、工资缺口、恐慌压缩的可贷额和失业率" />}
    {(!credit || !enabled) && <div className="cockpit-credit-guide" role="status">
      <div className="cockpit-credit-guide-copy">
        <strong>{enabled ? '当月暂无工资授信结算数据' : '当前未启用按合格资产与银行资本授信'}</strong>
        <p>
          {enabled
            ? '银行工资授信规则已经开启。向前推进一期后，系统将结算并展示当月贷款发放、本金实还与工资资金缺口。'
            : '开启后可观测金融恐慌与资本缓冲约束下的工资融资缺口与用工削减。点击右侧按钮直接定位到银行工资授信设置（不会自动修改规则或重置世界）。'}
        </p>
      </div>
      {enabled
        ? <Button variant="primary" disabled={!canAdvance} onClick={() => void mutate('/api/step', { ticks: 1 }).catch(() => undefined)}>
            <StepForward size={15} aria-hidden /> 前进一期
          </Button>
        : <Button variant="primary" onClick={() => openWorkbench('chaos', 'chaos-credit-rules')}>
            <SlidersHorizontal size={15} aria-hidden /> 打开银行工资授信设置 <ArrowRight size={14} aria-hidden />
          </Button>}
    </div>}
  </Panel>
}

const anchors = [
  ['market', '市场基准', '低干预、价格自由浮动与硬预算约束'],
  ['keynesian', '凯恩斯', '逆周期财政支出与稳定总需求'],
  ['ogas', 'OGAS', '高遥测精度与投入产出计划协同'],
  ['angang', '社会民主', '高职场民主参与与共享分配权重'],
] as const

export default function Cockpit() {
  const state = useSession((store) => store.snapshot)
  const busy = useSession((store) => store.busy)
  const edits = usePolicyEdits()
  const [duration, setDuration] = useState('10')
  if (!state) return <Empty>正在加载模拟会话…</Empty>

  const report = state.latest_report
  const durationValue = Number(duration)
  const durationValid = Number.isInteger(durationValue) && durationValue >= 1 && durationValue <= 60
  const activeShock = state.shock_options.find((option) => option.id === state.active_shock)

  return <div className="cockpit">
    <CockpitKpiRibbon state={state} />

    <CockpitPreviews snapshot={state} shocks={
      <Panel title="外生冲击控制" className="cockpit-shock-panel"
        subtitle="冲击到期后，影响会在恢复期逐月减弱。"
        action={<Badge tone={state.shock_recovering ? 'accent' : state.shock_ticks_remaining ? 'negative' : 'neutral'}>
        {state.shock_ticks_remaining ? `${activeShock?.label_zh ?? state.active_shock} · ${state.shock_recovering ? '恢复期剩余' : '预计结束还需'} ${state.shock_ticks_remaining} 月` : '无激活冲击'}
      </Badge>}>
        <div className="cockpit-shock-controls">
          <div className="cockpit-smart-shock">
            <Switch id="cockpit-smart-shock" checked={Boolean(state.smart_shock_enabled)} disabled={Boolean(busy)}
              aria-describedby="cockpit-smart-shock-help"
              onCheckedChange={(enabled) => void mutate('/api/shock/auto', { enabled }).catch(() => undefined)} />
            <label htmlFor="cockpit-smart-shock">智能仿真冲击</label>
            <p id="cockpit-smart-shock-help">按月模拟低频外部事件。全球压力升高时，衰退、金融恐慌和供应中断更容易发生。不同事件的持续时间各异，沙盘可能连续多年平稳。</p>
          </div>
          <label className="form-field cockpit-duration">手动持续月数
            <input type="number" min={1} max={60} step={1} value={duration} onChange={(event) => setDuration(event.target.value)} />
          </label>
          <div className="cockpit-actions">
            {state.shock_options.map(({ id, label_zh }) => <Button key={id}
              aria-pressed={state.active_shock === id} disabled={Boolean(busy) || (id !== 'None' && !durationValid)}
              onClick={() => void mutate('/api/shock', { shock: id, duration: id === 'None' ? 0 : durationValue }).catch(() => undefined)}>
              {label_zh}
            </Button>)}
          </div>
          {!durationValid && <div className="cockpit-shock-error"><Banner>冲击持续月数须为 1–60 的整数。</Banner></div>}
        </div>
      </Panel>
    } />

    <CreditTransmission
      report={report}
      history={state.report_history}
      enabled={Boolean(state.world_physics.asset_based_payroll_credit)}
      shockOptions={state.shock_options}
    />

    <Panel title="制度参考锚点" subtitle="装载财政与货币政策的参考草案。经济学派闭合请在「混沌实验室」的世界物理中选择。" className="cockpit-anchor-panel">
      <div className="cockpit-anchors">
        {anchors.map(([id, label, desc]) => {
          const active = state.active_policy_anchor === id && !edits.pending.size
          return <button
            key={id}
            type="button"
            className="cockpit-anchor-card"
            disabled={Boolean(busy)}
            aria-pressed={active}
            onClick={() => {
              edits.flush()
              void mutate('/api/anchor', { anchor: id }).catch(() => undefined)
            }}
          >
            <div className="cockpit-anchor-head">
              <strong>{label}</strong>
              {active && <span className="cockpit-anchor-dot" aria-hidden="true" />}
            </div>
            <small>{desc}</small>
          </button>
        })}
      </div>
    </Panel>

    <div className="cockpit-workspace">
      <PolicyDrawer state={state} edits={edits} />
      <Panel title="国家账本" action={report?.negotiated_worker_distributions !== undefined
        ? <Badge tone="accent">当月职工实收分红 {fmt(report.negotiated_worker_distributions)}</Badge> : undefined}>
        <Tabs.Root defaultValue="ledger">
          <Tabs.List aria-label="账本分类" className="subtabs cockpit-ledger-tabs">
            <Tabs.Trigger className="subtab" value="ledger">SFC 复式桑基图与部类</Tabs.Trigger>
            <Tabs.Trigger className="subtab" value="population">人口与生态</Tabs.Trigger>
            <Tabs.Trigger className="subtab" value="forensics">POMDP 迷雾与稽查</Tabs.Trigger>
          </Tabs.List>
          <Tabs.Content className="subtab-content cockpit-analysis" value="ledger"><Ledger state={state} /></Tabs.Content>
          <Tabs.Content className="subtab-content cockpit-analysis" value="population"><Demographics state={state} /></Tabs.Content>
          <Tabs.Content className="subtab-content cockpit-analysis" value="forensics"><Forensics state={state} /></Tabs.Content>
        </Tabs.Root>
      </Panel>
    </div>
  </div>
}
