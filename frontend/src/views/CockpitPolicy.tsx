import * as Tabs from '@radix-ui/react-tabs'
import { Fragment, useCallback, useEffect, useRef, useState } from 'react'
import { MorphTabList } from '../components/MorphTabs'
import { Badge, Panel } from '../components/ui'
import { pct, signed } from '../lib/format'
import { mutate, useSession } from '../lib/store'
import type { PolicyAnchor, PolicyPrimitives, StateSnapshotDto } from '../lib/types'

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

type AnchorBaselineMap = Partial<Record<ScalarKey | ArrayKey, number>>

const MARKET_BASELINES: AnchorBaselineMap = {
  admin_price_weight: 0.05,
  guided_price: 1.0,
  rationing_weight: 0.0,
  price_band_limit: 0.15,
  bailout_rate: 0.05,
  bankruptcy_equity_threshold: -0.05,
  policy_credit_quota: 0.10,
  share_capital: 0.65,
  share_labor: 0.20,
  share_state: 0.15,
  workplace_democracy: 0.25,
  income_tax_base: 0.15,
  income_tax_progressivity: 0.15,
  corp_tax_rate: 0.22,
  vat_rate: 0.08,
  carbon_tax_rate: 0.02,
  welfare_transfer_share: 0.06,
  public_investment_share: 0.16,
  policy_interest_rate: 0.035,
  reserve_requirement: 0.10,
  car_minimum: 0.08,
  lcr_minimum: 0.15,
  stock_market_openness: 0.85,
  lolr_facility_cap: 0.25,
  centralization_degree: 0.45,
  telemetry_investment: 0.005,
  audit_probability: 0.15,
  audit_penalty_mult: 2.5,
  ratchet_coefficient: 0.15,
  whistleblower_bounty: 0.01,
}

const ANCHOR_BASELINES: Record<PolicyAnchor, AnchorBaselineMap> = {
  market: MARKET_BASELINES,
  keynesian: {
    ...MARKET_BASELINES,
    public_investment_share: 0.24,
    welfare_transfer_share: 0.11,
    income_tax_progressivity: 0.24,
    policy_interest_rate: 0.025,
    stock_market_openness: 0.78,
    centralization_degree: 0.42,
  },
  ogas: {
    ...MARKET_BASELINES,
    admin_price_weight: 0.68,
    rationing_weight: 0.58,
    centralization_degree: 0.76,
    stock_market_openness: 0.08,
    telemetry_investment: 0.045,
    audit_probability: 0.50,
    ratchet_coefficient: 0.04,
    share_capital: 0.10,
    share_labor: 0.25,
    share_state: 0.65,
  },
  angang: {
    ...MARKET_BASELINES,
    admin_price_weight: 0.28,
    rationing_weight: 0.18,
    workplace_democracy: 0.90,
    share_capital: 0.15,
    share_labor: 0.55,
    share_state: 0.30,
    centralization_degree: 0.32,
    telemetry_investment: 0.025,
    stock_market_openness: 0.35,
  },
}

function anchorBaseline(anchor: PolicyAnchor | null | undefined, field: Field): number | undefined {
  if (!anchor) return undefined
  return ANCHOR_BASELINES[anchor]?.[field[0]]
}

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

  function stageMany(changes: Change[]) {
    for (const change of changes) {
      staged.current.delete(change.key)
      staged.current.set(change.key, change)
    }
    setPending((previous) => {
      const next = new Map(previous)
      for (const change of changes) next.set(change.key, change)
      return next
    })
    window.clearTimeout(timer.current)
    timer.current = window.setTimeout(flush, 180)
  }

  function stage(change: Change) {
    stageMany([change])
  }

  return { stage, stageMany, flush, pending }
}

const SIMPLEX_VK = [132, 24] as const
const SIMPLEX_VL = [38, 186] as const
const SIMPLEX_VS = [226, 186] as const

function baryToXy(k: number, l: number, s: number): [number, number] {
  const total = k + l + s
  const nk = total > 1e-9 ? k / total : 1 / 3
  const nl = total > 1e-9 ? l / total : 1 / 3
  const ns = total > 1e-9 ? s / total : 1 / 3
  return [
    nk * SIMPLEX_VK[0] + nl * SIMPLEX_VL[0] + ns * SIMPLEX_VS[0],
    nk * SIMPLEX_VK[1] + nl * SIMPLEX_VL[1] + ns * SIMPLEX_VS[1],
  ]
}

function xyToBary(x: number, y: number): [number, number, number] {
  const [x1, y1] = SIMPLEX_VK
  const [x2, y2] = SIMPLEX_VL
  const [x3, y3] = SIMPLEX_VS
  const det = (y2 - y3) * (x1 - x3) + (x3 - x2) * (y1 - y3)
  let k = Math.max(0, ((y2 - y3) * (x - x3) + (x3 - x2) * (y - y3)) / det)
  let l = Math.max(0, ((y3 - y1) * (x - x3) + (x1 - x3) * (y - y3)) / det)
  let s = Math.max(0, 1 - (((y2 - y3) * (x - x3) + (x3 - x2) * (y - y3)) / det) - (((y3 - y1) * (x - x3) + (x1 - x3) * (y - y3)) / det))
  const sum = k + l + s || 1
  k = Math.round((k / sum) * 1000) / 1000
  l = Math.round((l / sum) * 1000) / 1000
  s = Math.max(0, Math.round((1 - k - l) * 1000) / 1000)
  return [k, l, s]
}

const SIMPLEX_ANCHORS = [
  { label: '市场', k: 0.65, l: 0.20, s: 0.15 },
  { label: 'OGAS', k: 0.10, l: 0.25, s: 0.65 },
  { label: '社民', k: 0.15, l: 0.55, s: 0.30 },
] as const

function AllocationSimplex({
  capital,
  labor,
  stateShare,
  onChange,
  onCommit,
}: {
  capital: number
  labor: number
  stateShare: number
  onChange: (k: number, l: number, s: number) => void
  onCommit: () => void
}) {
  const svgRef = useRef<SVGSVGElement>(null)
  const draggingRef = useRef(false)
  const total = capital + labor + stateShare
  const nk = total > 1e-9 ? capital / total : 0.5
  const nl = total > 1e-9 ? labor / total : 0.25
  const ns = total > 1e-9 ? stateShare / total : 0.25
  const [px, py] = baryToXy(nk, nl, ns)

  function applyPointer(clientX: number, clientY: number) {
    const svg = svgRef.current
    if (!svg) return
    const rect = svg.getBoundingClientRect()
    if (!rect.width || !rect.height) return
    const x = ((clientX - rect.left) / rect.width) * 264
    const y = ((clientY - rect.top) / rect.height) * 212
    const [k, l, s] = xyToBary(x, y)
    onChange(k, l, s)
  }

  return (
    <div className="allocation-simplex">
      <div className="allocation-simplex-head">
        <span>分配三元重心</span>
        <span className="mono">
          K {(nk * 100).toFixed(0)}% · L {(nl * 100).toFixed(0)}% · S {(ns * 100).toFixed(0)}%
        </span>
      </div>
      <svg
        ref={svgRef}
        className="simplex-svg"
        viewBox="0 0 264 212"
        role="group"
        tabIndex={0}
        aria-label="资本、劳动与国家分配权重三元重心控制器，支持拖拽或方向键调整"
        onPointerDown={(event) => {
          draggingRef.current = true
          event.currentTarget.setPointerCapture(event.pointerId)
          applyPointer(event.clientX, event.clientY)
        }}
        onPointerMove={(event) => {
          if (!draggingRef.current) return
          applyPointer(event.clientX, event.clientY)
        }}
        onPointerUp={(event) => {
          if (!draggingRef.current) return
          draggingRef.current = false
          event.currentTarget.releasePointerCapture(event.pointerId)
          onCommit()
        }}
        onPointerCancel={() => { draggingRef.current = false }}
        onKeyDown={(event) => {
          const step = 0.02
          let next: [number, number, number] | null = null
          if (event.key === 'ArrowUp') next = [Math.min(1, nk + step), Math.max(0, nl - step / 2), Math.max(0, ns - step / 2)]
          else if (event.key === 'ArrowDown') next = [Math.max(0, nk - step), nl + step / 2, ns + step / 2]
          else if (event.key === 'ArrowLeft') next = [nk, Math.min(1, nl + step), Math.max(0, ns - step)]
          else if (event.key === 'ArrowRight') next = [nk, Math.max(0, nl - step), Math.min(1, ns + step)]
          if (!next) return
          event.preventDefault()
          const sum = next[0] + next[1] + next[2] || 1
          const k = Math.round((next[0] / sum) * 1000) / 1000
          const l = Math.round((next[1] / sum) * 1000) / 1000
          const s = Math.max(0, Math.round((1 - k - l) * 1000) / 1000)
          onChange(k, l, s)
          onCommit()
        }}
      >
        <polygon
          className="simplex-triangle"
          points={`${SIMPLEX_VK[0]},${SIMPLEX_VK[1]} ${SIMPLEX_VL[0]},${SIMPLEX_VL[1]} ${SIMPLEX_VS[0]},${SIMPLEX_VS[1]}`}
        />
        {[0.25, 0.5, 0.75].map((frac) => {
          const [a1, b1] = baryToXy(frac, 1 - frac, 0)
          const [a2, b2] = baryToXy(frac, 0, 1 - frac)
          const [c1, d1] = baryToXy(0, frac, 1 - frac)
          const [c2, d2] = baryToXy(1 - frac, frac, 0)
          const [e1, f1] = baryToXy(0, 1 - frac, frac)
          const [e2, f2] = baryToXy(1 - frac, 0, frac)
          return (
            <g key={frac} className="simplex-grid">
              <line x1={a1} y1={b1} x2={a2} y2={b2} />
              <line x1={c1} y1={d1} x2={c2} y2={d2} />
              <line x1={e1} y1={f1} x2={e2} y2={f2} />
            </g>
          )
        })}
        <g className="simplex-guides">
          <line x1={px} y1={py} x2={SIMPLEX_VK[0]} y2={SIMPLEX_VK[1]} />
          <line x1={px} y1={py} x2={SIMPLEX_VL[0]} y2={SIMPLEX_VL[1]} />
          <line x1={px} y1={py} x2={SIMPLEX_VS[0]} y2={SIMPLEX_VS[1]} />
        </g>
        {SIMPLEX_ANCHORS.map((anchor) => {
          const [ax, ay] = baryToXy(anchor.k, anchor.l, anchor.s)
          return (
            <g key={anchor.label} className="simplex-anchor">
              <circle cx={ax} cy={ay} r={2.3} />
              <text x={ax} y={ay - 5} textAnchor="middle">{anchor.label}</text>
            </g>
          )
        })}
        <text className="simplex-vertex" x={SIMPLEX_VK[0]} y={SIMPLEX_VK[1] - 8} textAnchor="middle">资本 K</text>
        <text className="simplex-vertex" x={SIMPLEX_VL[0] - 4} y={SIMPLEX_VL[1] + 15} textAnchor="start">劳动 L</text>
        <text className="simplex-vertex" x={SIMPLEX_VS[0] + 4} y={SIMPLEX_VS[1] + 15} textAnchor="end">国家 S</text>
        <circle className="simplex-puck-ring" cx={px} cy={py} r={9} />
        <circle className="simplex-puck" cx={px} cy={py} r={5} />
      </svg>
    </div>
  )
}

function PolicyControl({ field, value, baseline, stage, flush }: {
  field: Field; value: number; baseline?: number; stage: (value: number) => void; flush: () => void
}) {
  const [, name, min, max, step = 0.001] = field
  const [editing, setEditing] = useState<string | null>(null)
  const diff = baseline !== undefined ? value - baseline : 0
  const showDelta = baseline !== undefined && Math.abs(diff) > 0.0015
  const baselinePct = baseline !== undefined && max > min
    ? Math.min(100, Math.max(0, ((baseline - min) / (max - min)) * 100))
    : null
  return <div className="cockpit-policy-row">
    <span className="policy-label-cell">
      <span>{name}</span>
      {showDelta && (
        <small className={`policy-delta ${diff > 0 ? 'text-accent' : 'text-positive'}`}>
          {signed(diff, step < 0.01 ? 3 : 2)}
        </small>
      )}
    </span>
    <div className="policy-slider-wrap">
      {baselinePct !== null && (
        <span
          className="policy-baseline-tick"
          style={{ left: `${baselinePct.toFixed(2)}%` }}
          title={`当前制度锚基准：${Number(baseline!.toFixed(4))}`}
          aria-hidden="true"
        />
      )}
      <input type="range" aria-label={`${name}滑块`} min={min} max={max} step={step} value={value}
        onChange={(event) => stage(event.target.valueAsNumber)} onPointerUp={flush} onBlur={flush} />
    </div>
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
  const { stage, stageMany, flush, pending } = edits
  function getValue(field: Field) {
    const key = field[5] === 'sector' ? `${field[0]}:${sector}` : field[0]
    return pending.get(key)?.value ?? policyValue(state.policy, field, sector)
  }
  function renderField(field: Field) {
    const key = field[5] === 'sector' ? `${field[0]}:${sector}` : field[0]
    return <PolicyControl key={key} field={field} value={getValue(field)}
      baseline={anchorBaseline(state.active_policy_anchor, field)}
      stage={(value) => stage({ key, field, sector, value })} flush={flush} />
  }
  const shareCapitalField = categories[1][1][2]
  const shareLaborField = categories[1][1][3]
  const shareStateField = categories[1][1][4]
  const { reform_fiscal_cost_share: cost, disorganization_multiplier: multiplier } = state.costs
  const disorganization = 1 - multiplier
  return <Panel title="政策工具抽屉" subtitle="连续政策原语 · 轨道菱形标示当前制度锚基准" action={<Badge tone="accent">24D</Badge>}>
    <Tabs.Root defaultValue={categories[0][0]} onValueChange={flush}>
      <MorphTabList aria-label="政策类别" className="cockpit-policy-tabs">
        {categories.map(([name]) => <Tabs.Trigger key={name} value={name} className="subtab">{name}</Tabs.Trigger>)}
      </MorphTabList>
      {categories.map(([name, fields]) => <Tabs.Content key={name} value={name} className="cockpit-policy-fields subtab-content">
        {fields.map((field) => <Fragment key={field[0]}>
          {name === '治理民主' && field[0] === 'share_capital' && (
            <AllocationSimplex
              capital={getValue(shareCapitalField)}
              labor={getValue(shareLaborField)}
              stateShare={getValue(shareStateField)}
              onChange={(k, l, s) => stageMany([
                { key: 'share_capital', field: shareCapitalField, sector, value: k },
                { key: 'share_labor', field: shareLaborField, sector, value: l },
                { key: 'share_state', field: shareStateField, sector, value: s },
              ])}
              onCommit={flush}
            />
          )}
          {renderField(field)}
        </Fragment>)}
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
