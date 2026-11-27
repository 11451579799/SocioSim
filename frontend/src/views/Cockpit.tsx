import * as Tabs from '@radix-ui/react-tabs'
import { useState } from 'react'
import { Badge, Banner, Button, Empty, Metric, Panel } from '../components/ui'
import { fmt, pct, signed } from '../lib/format'
import { mutate, useSession } from '../lib/store'
import PolicyDrawer, { usePolicyEdits } from './CockpitPolicy'
import { Demographics, Forensics, Ledger } from './CockpitLedger'
import { CockpitPreviews } from './CockpitPreviews'
import './Cockpit.css'

const anchors = [
  ['market', '市场基准'], ['keynesian', '凯恩斯'], ['ogas', 'OGAS'], ['angang', '社会民主'],
] as const

export default function Cockpit() {
  const state = useSession((store) => store.snapshot)
  const busy = useSession((store) => store.busy)
  const edits = usePolicyEdits()
  const [duration, setDuration] = useState('10')
  const [anchor, setAnchor] = useState<{ id: string; policy: string }>()
  if (!state) return <Empty>正在加载模拟会话…</Empty>

  const report = state.latest_report
  const prior = state.report_history.at(-2)
  const delta = report && prior?.real_gdp ? (report.real_gdp / prior.real_gdp - 1) * 100 : null
  const durationValue = Number(duration)
  const durationValid = Number.isInteger(durationValue) && durationValue >= 1 && durationValue <= 60
  const activeShock = state.shock_options.find((option) => option.id === state.active_shock)

  return <div className="cockpit">
    <section className="cockpit-kpis" aria-label="宏观指标">
      <Metric label="实际 GDP" value={fmt(report?.real_gdp)}
        detail={<>环比 {signed(delta, 2, '%')} · 失业率 {pct(report?.unemployment_rate)}</>} />
      <Metric label="名义增加值" value={fmt(report?.nominal_gdp)}
        detail={<>总产出 {fmt(report?.gross_output)} · CPI {fmt(report?.cpi, 3)}</>} />
      <Metric label="社会稳定度" value={pct(report?.politics.social_stability_index)} tone="positive"
        detail={<>政策公信力 {pct(report?.politics.policy_credibility)}</>} />
      <Metric label="供应链瓶颈" value={pct(report?.supply_chain_bottleneck)} tone="accent"
        detail={<>短缺率 {pct(report?.shortage_ratio)}</>} />
      <Metric label="货币供应 M1" value={fmt(report?.money_supply_m1)}
        detail={<>风险加权 CAR {pct(state.ledger.bank_car)} · Tier-1 / 总资产 {pct(state.ledger.bank_tier1_leverage_ratio)}</>} />
    </section>

    <CockpitPreviews snapshot={state} shocks={
      <Panel title="外生冲击控制" className="cockpit-shock-panel" action={<Badge tone={state.shock_ticks_remaining ? 'negative' : 'neutral'}>
        {state.shock_ticks_remaining ? (activeShock?.label_zh ?? state.active_shock) + ' · ' + state.shock_ticks_remaining + ' 月' : '无激活冲击'}
      </Badge>}>
        <div className="cockpit-shock-controls">
          <label className="form-field cockpit-duration">持续月数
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
      <Panel title="制度参考锚点" className="cockpit-anchor-panel">
        <div className="cockpit-actions cockpit-anchors">
          {anchors.map(([id, label]) => <Button key={id} disabled={Boolean(busy)}
            aria-pressed={anchor?.id === id && anchor.policy === JSON.stringify(state.policy) && !edits.pending.size}
            onClick={() => {
              edits.flush()
              void mutate('/api/anchor', { anchor: id })
                .then((next) => setAnchor({ id, policy: JSON.stringify(next.policy) })).catch(() => undefined)
            }}>
            {label}
          </Button>)}
        </div>
      </Panel>

    <div className="cockpit-workspace">
      <PolicyDrawer state={state} edits={edits} />
      <Panel title="国家账本">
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
