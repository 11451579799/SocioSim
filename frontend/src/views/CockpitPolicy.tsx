import * as Tabs from '@radix-ui/react-tabs'
import { useCallback, useEffect, useRef, useState } from 'react'
import { Badge, Panel } from '../components/ui'
import { pct } from '../lib/format'
import { mutate, useSession } from '../lib/store'
import type { PolicyPrimitives, StateSnapshotDto } from '../lib/types'

type ArrayKey = 'admin_price_weight' | 'rationing_weight' | 'bailout_rate' | 'guided_price'
type ScalarKey = Exclude<keyof PolicyPrimitives, ArrayKey>
type Field = [ScalarKey, string, number, number, number?] | [ArrayKey, string, number, number, number, 'all' | 'sector']

const categories: [string, Field[]][] = [
  ['定价配给', [
    ['admin_price_weight', '全行业行政定价', 0, 1, 0.001, 'all'],
    ['rationing_weight', '全行业实物配给', 0, 1, 0.001, 'all'],
    ['price_band_limit', '价格波动带宽', 0.01, 1],
    ['bailout_rate', '全行业纾困比例', 0, 1, 0.001, 'all'],
    ['guided_price', '所选部门指导价格', 0.05, 50, 0.01, 'sector'],
  ]],
  ['治理民主', [
    ['workplace_democracy', '工作场所民主', 0, 1],
    ['centralization_degree', '中央集权度', 0, 1],
    ['share_capital', '资本分配权重', 0, 1],
    ['share_labor', '劳动分配权重', 0, 1],
    ['share_state', '国家分配权重', 0, 1],
  ]],
  ['财税生态', [
    ['income_tax_base', '基础所得税率', 0, 0.65],
    ['income_tax_progressivity', '所得税累进率', 0, 0.5],
    ['corp_tax_rate', '企业税率', 0, 0.6],
    ['vat_rate', '增值税率', 0, 0.35],
    ['carbon_tax_rate', '碳税率', 0, 0.30],
    ['welfare_transfer_share', '福利转移占比', 0, 0.25],
    ['public_investment_share', '公共投资占比', 0.05, 0.50],
  ]],
  ['金融遥测', [
    ['policy_interest_rate', '政策利率', 0, 0.25],
    ['reserve_requirement', '准备金率', 0.02, 0.40],
    ['car_minimum', 'CAR 下限', 0.04, 0.25],
    ['lcr_minimum', 'LCR 下限', 0.05, 0.50],
    ['stock_market_openness', '股票市场开放度', 0, 1],
    ['lolr_facility_cap', '最后贷款人额度', 0, 1],
    ['policy_credit_quota', '政策信贷配额', 0, 1],
    ['bankruptcy_equity_threshold', '破产净值阈值', -0.5, 0.2],
    ['telemetry_investment', '遥测投资占比', 0, 0.08],
    ['audit_probability', '稽核概率', 0, 1],
    ['audit_penalty_mult', '稽核惩罚倍数', 0.5, 10, 0.01],
    ['ratchet_coefficient', '棘轮系数', 0, 1],
    ['whistleblower_bounty', '举报奖励', 0, 0.10],
  ]],
];

const overrides: Field[] = [
  ['admin_price_weight', '行政定价权重', 0, 1, 0.001, 'sector'],
  ['rationing_weight', '实物配给权重', 0, 1, 0.001, 'sector'],
  ['bailout_rate', '纾困比例', 0, 1, 0.001, 'sector'],
]

export function Meter({ label, value, fraction, tone = 'accent' }: {
  label: string; value: string; fraction?: number; tone?: 'accent' | 'positive' | 'negative'
}) {
  const progress = fraction == null || !Number.isFinite(fraction) ? 0 : Math.max(0, Math.min(1, fraction))
  return <div className={`cockpit-meter cockpit-meter--${tone}`}>
    <div><span>{label}</span><strong>{value}</strong></div>
    <div className="cockpit-meter-track" aria-hidden="true"><span style={{ width: `${progress * 100}%` }} /></div>
  </div>
}

export function SectorSelect({ state, label }: { state: StateSnapshotDto; label: string }) {
  const sector = useSession((store) => store.selectedSector)
  const selectSector = useSession((store) => store.selectSector)
  return <label className="form-field">{label}
    <select value={sector} onChange={(event) => selectSector(Number(event.target.value))}>
      {state.sectors.map((entry) => <option value={entry.index} key={entry.index}>{entry.name_zh}</option>)}
    </select>
  </label>
}

function policyValue(policy: PolicyPrimitives, field: Field, sector: number) {
  if (field.length !== 6) return policy[field[0]]
  if (field[5] === 'all') {
    const values = policy[field[0]]
    return values.reduce((sum, value) => sum + value, 0) / values.length
  }
  return policy[field[0]][sector]
}

type Change = { key: string; field: Field; sector: number; value: number }

export function usePolicyEdits() {
  const staged = useRef(new Map<string, Change>())
  const timer = useRef<number | undefined>(undefined)
  const [pending, setPending] = useState(new Map<string, Change>())
  const flush = useCallback(() => {
    window.clearTimeout(timer.current)
    const changes = [...staged.current.values()]
    staged.current.clear()
    if (!changes.length) return
    void mutate('/api/policy', (state) => {
      const policy = structuredClone(state.policy)
      for (const { field, sector, value } of changes) {
        if (field.length !== 6) policy[field[0]] = value
        else if (field[5] === 'all') policy[field[0]].fill(value)
        else policy[field[0]][sector] = value
      }
      return { policy }
    }).catch(() => undefined).finally(() => {
      setPending((previous) => {
        const next = new Map(previous)
        for (const change of changes) {
          if (next.get(change.key) === change) next.delete(change.key)
        }
        return next
      })
    })
  }, [])
  useEffect(() => flush, [flush])

  function stage(change: Change) {
    staged.current.delete(change.key)
    staged.current.set(change.key, change)
    setPending((previous) => new Map(previous).set(change.key, change))
    window.clearTimeout(timer.current)
    timer.current = window.setTimeout(flush, 180)
  }

  return { stage, flush, pending }
}

function PolicyControl({ field, value, stage, flush }: {
  field: Field; value: number; stage: (value: number) => void; flush: () => void
}) {
  const [, name, min, max, step = 0.001] = field
  const [editing, setEditing] = useState<string | null>(null)
  return <div className="cockpit-policy-row">
    <span>{name}</span>
    <input type="range" aria-label={`${name}滑块`} min={min} max={max} step={step} value={value}
      onChange={(event) => stage(event.target.valueAsNumber)} onPointerUp={flush} onBlur={flush} />
    <input type="number" aria-label={`${name}数值`} min={min} max={max} step="any"
      value={editing ?? Number(value.toFixed(6))}
      onChange={(event) => setEditing(event.target.value)}
      onBlur={(event) => {
        if (editing != null && Number.isFinite(event.target.valueAsNumber)) {
          const bounded = Math.min(max, Math.max(min, event.target.valueAsNumber))
          if (bounded !== value) stage(bounded)
        }
        setEditing(null)
        flush()
      }}
      onKeyDown={(event) => {
        if (event.key === 'Enter') event.currentTarget.blur()
      }} />
  </div>
}

export default function PolicyDrawer({ state, edits }: {
  state: StateSnapshotDto; edits: ReturnType<typeof usePolicyEdits>
}) {
  const sector = useSession((store) => store.selectedSector)
  const { stage, flush, pending } = edits
  function renderField(field: Field) {
    const key = field[5] === 'sector' ? `${field[0]}:${sector}` : field[0]
    return <PolicyControl key={key} field={field} value={pending.get(key)?.value ?? policyValue(state.policy, field, sector)}
      stage={(value) => stage({ key, field, sector, value })} flush={flush} />
  }
  const { reform_fiscal_cost_share: cost, disorganization_multiplier: multiplier } = state.costs
  const disorganization = 1 - multiplier
  return <Panel title="政策工具抽屉" subtitle="连续政策原语" action={<Badge tone="accent">24D</Badge>}>
    <Tabs.Root defaultValue={categories[0][0]} onValueChange={flush}>
      <Tabs.List aria-label="政策类别" className="subtabs cockpit-policy-tabs">
        {categories.map(([name]) => <Tabs.Trigger key={name} value={name} className="subtab">{name}</Tabs.Trigger>)}
      </Tabs.List>
      {categories.map(([name, fields]) => <Tabs.Content key={name} value={name} className="cockpit-policy-fields subtab-content">
        {fields.map(renderField)}
      </Tabs.Content>)}
    </Tabs.Root>
    <section className="cockpit-inset cockpit-reform">
      <h3>改革成本预览</h3>
      <p className="cockpit-note" role="status">{pending.size ? '正在提交政策调整…' : '当前草案 · Rust 核算'}</p>
      <Meter label="Φ_reform · 财政成本占比" value={pct(cost)} fraction={cost / 0.18} />
      <Meter label="Ω_disorg · 失序损耗" value={pct(disorganization)} fraction={disorganization / 0.45} tone="negative" />
    </section>
    <section className="cockpit-sector">
      <h3>分部门参数</h3>
      <SectorSelect state={state} label="选择部门" />
      {overrides.map(renderField)}
    </section>
  </Panel>
}
