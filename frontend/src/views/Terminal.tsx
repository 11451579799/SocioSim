import { ChevronDown } from 'lucide-react'
import { motion } from 'motion/react'
import { useId, useMemo, useState } from 'react'
import { Panel } from '../components/ui'
import { SPRING_SNAPPY } from '../lib/morph'
import { mutate, useSession } from '../lib/store'
import { fmt, pct, signed } from '../lib/format'
import { TerminalChart, ranges, type TerminalRange } from './TerminalChart'
import './Terminal.css'

type Snapshot = NonNullable<ReturnType<typeof useSession.getState>['snapshot']>
export type TerminalReport = NonNullable<Snapshot['latest_report']>
type Sector = Snapshot['sectors'][number]

const fields = [
  ['admin_price_weight', '行政定价权重'],
  ['rationing_weight', '实物配给权重'],
  ['bailout_rate', '纾困比例'],
] as const

const columns = [
  ['name_zh', '部门'], ['price', '价格'], ['labor_value', '劳动价值'], ['gap', '价差'],
] as const

type SortKey = typeof columns[number][0]
const gap = (sector: Sector, nominalLaborValue = sector.labor_value) => sector.price - nominalLaborValue
const collator = new Intl.Collator('zh-CN')

function SectorInspector({ sector, policy, expanded, toggle, nominalLaborValue = sector.labor_value }: {
  sector: Sector; policy: Snapshot['policy']; expanded: boolean; toggle: () => void; nominalLaborValue?: number
}) {
  const detailsId = useId()
  const busy = useSession(state => state.busy)
  const [draft, setDraft] = useState<Partial<Record<typeof fields[number][0], string>>>({})
  const [saving, setSaving] = useState(false)
  const [notice, setNotice] = useState<{ text: string; error: boolean }>()
  const metrics = [
    ['价格 Pₛ', fmt(sector.price, 3)], ['劳动价值 vₛ × MELT', fmt(nominalLaborValue, 3)],
    ['产出', fmt(sector.output)], ['需求', fmt(sector.demand)], ['库存', fmt(sector.inventory)],
    ['资本存量', fmt(sector.capital_stock)], ['企业存款', fmt(sector.firm_deposits)], ['银行贷款', fmt(sector.bank_loans)],
    ['直接劳动', fmt(sector.direct_labor, 3)], ['资本系数', fmt(sector.capital_coeff, 3)],
    ['TFP', fmt(sector.tfp, 3)], ['Tobin’s Q', fmt(sector.tobin_q, 3)], ['EFP', pct(sector.efp)],
  ]
  const valid = Object.values(draft).every(value => value.trim() !== '' && Number.isFinite(Number(value)) && Number(value) >= 0 && Number(value) <= 1)

  async function save() {
    if (!valid || saving) return
    setSaving(true)
    setNotice(undefined)
    try {
      await mutate('/api/policy', latest => {
        const policy = structuredClone(latest.policy)
        for (const [key] of fields) {
          if (draft[key] !== undefined) policy[key][sector.index] = Number(draft[key])
        }
        return { policy }
      })
      setDraft({})
      setNotice({ text: '部门参数已保存', error: false })
    } catch (error) {
      setNotice({ text: error instanceof Error ? error.message : String(error), error: true })
    } finally {
      setSaving(false)
    }
  }

  return <section className="terminal-inspector">
    <h3>
      <button className="terminal-inspector-trigger" type="button"
        aria-expanded={expanded} aria-controls={detailsId} onClick={toggle}>
        {sector.name_zh}<ChevronDown size={17} aria-hidden="true" />
      </button>
    </h3>
    <div id={detailsId} hidden={!expanded}>
      <div className="terminal-sector-meta">{sector.department}{sector.is_necessity ? ' · 必需品' : ''}</div>
      <dl className="terminal-sector-metrics">
        {metrics.map(([label, value]) => <div key={label}><dt>{label}</dt><dd>{value}</dd></div>)}
      </dl>
      <form onSubmit={event => { event.preventDefault(); void save() }}>
        <h4>部门政策参数</h4>
        {fields.map(([key, label]) => <label key={key}><span>{label}</span>
          <input type="number" min="0" max="1" step="any" required disabled={saving}
            value={draft[key] ?? policy[key][sector.index] ?? ''}
            onChange={event => setDraft(current => ({ ...current, [key]: event.target.value }))} />
        </label>)}
        <button className="terminal-button terminal-save" disabled={!!busy || saving || !valid || Object.keys(draft).length === 0} type="submit">
          {saving ? '保存中…' : '保存部门参数'}
        </button>
        {notice && <p role={notice.error ? 'alert' : 'status'}>{notice.text}</p>}
      </form>
    </div>
  </section>
}

export default function Terminal() {
  const snapshot = useSession(state => state.snapshot)
  const selectedSector = useSession(state => state.selectedSector)
  const selectSector = useSession(state => state.selectSector)
  const [range, setRange] = useState<TerminalRange>('60M')
  const [inspectorExpanded, setInspectorExpanded] = useState(true)
  const [sort, setSort] = useState<{ key: SortKey; descending: boolean }>({ key: 'gap', descending: true })
  const history = useMemo(() => {
    // Cursor snapshots already carry the ordered history including the latest month.
    if (snapshot?.history_cursor) return snapshot.report_history
    const reports = new Map<number, TerminalReport>()
    for (const report of snapshot?.report_history ?? []) reports.set(report.tick, report)
    if (snapshot?.latest_report) reports.set(snapshot.latest_report.tick, snapshot.latest_report)
    return [...reports.values()].sort((a, b) => a.tick - b.tick)
  }, [snapshot])

  if (!snapshot) return <Panel title="市场终端"><div className="terminal-empty">正在等待模拟快照。</div></Panel>

  const latest = snapshot.latest_report
  const windowStart = range === 'ALL' ? -Infinity : (history.at(-1)?.tick ?? 0) - parseInt(range, 10) + 1
  const observations = history.filter(report => report.tick >= windowStart).map(report => report.finance.stock_index).filter(Number.isFinite)
  const prior = latest ? history.find(report => report.tick === latest.tick - 1)?.finance.stock_index : undefined
  const close = latest?.finance.stock_index
  const delta = Number.isFinite(close) && prior !== undefined && Number.isFinite(prior) && prior !== 0 ? close! / prior - 1 : undefined
  const quoteGroups: { title: string; items: [string, string][] }[] = [
    {
      title: '行情与估值',
      items: [
        ['区间最高', fmt(observations.length ? Math.max(...observations) : undefined)],
        ['区间最低', fmt(observations.length ? Math.min(...observations) : undefined)],
        ['基本面估值', fmt(latest?.finance.fundamental_value)],
        ['Tobin’s Q', fmt(latest?.finance.mean_tobin_q, 3)],
        ['CPI MoM', pct(latest?.inflation_monthly)],
        ['MELT', fmt(latest?.melt, 4)],
      ],
    },
    {
      title: '银行稳健',
      items: [
        ['风险加权 CAR', pct(latest?.bank_car)],
        ['流动性 LCR', pct(latest?.bank_lcr)],
        ['Tier-1 / 总资产', pct(latest?.bank_tier1_leverage_ratio)],
        ['EFP', pct(latest?.finance.mean_efp)],
      ],
    },
    {
      title: 'BH98 微观结构',
      items: [
        ['Chartist %', pct(latest?.finance.chartist_share)],
        ['真实订单流', fmt(latest?.finance.order_flow, 3)],
        ['投机换手', fmt(latest?.finance.turnover, 3)],
        ['基本面派订单', fmt(latest?.finance.fundamentalist_order, 3)],
        ['图表派订单', fmt(latest?.finance.chartist_order, 3)],
        ['价格冲击 Δln P', pct(latest?.finance.price_log_change)],
      ],
    },
  ]

  const moneyLabor = latest?.sector_labor_values
  const nominalLabor = (sector: Sector) => moneyLabor?.[sector.index] ?? sector.labor_value
  const sectors = [...snapshot.sectors].sort((a, b) => {
    const comparison = sort.key === 'name_zh' ? collator.compare(a.name_zh, b.name_zh)
      : sort.key === 'gap' ? gap(a, nominalLabor(a)) - gap(b, nominalLabor(b))
      : a[sort.key] - b[sort.key]
    return (sort.descending ? -comparison : comparison) || a.index - b.index
  })
  const largestGap = Math.max(0, ...sectors.map(sector => Math.abs(gap(sector, nominalLabor(sector))))) || 1
  const inspected = snapshot.sectors.find(sector => sector.index === selectedSector) ?? snapshot.sectors[0]

  function inspectSector(index: number) {
    if (index === inspected?.index && inspectorExpanded) return
    selectSector(index)
    setInspectorExpanded(true)
  }

  return <div className="terminal">
    <div className="terminal-quotes" aria-label="行情快照">
      <div className="terminal-main-quote">
        <span>BH98-EQI</span>
        <strong>{fmt(close)}</strong>
        <small className={delta === undefined || delta === 0 ? '' : delta > 0 ? 'terminal-up' : 'terminal-down'}>
          {delta === undefined ? '—' : signed(delta * 100) + '%'} MoM
        </small>
      </div>
      <div className="terminal-quote-groups">
        {quoteGroups.map((group) => (
          <section key={group.title} className="terminal-quote-group" aria-label={group.title}>
            <header className="terminal-quote-group-title">{group.title}</header>
            <div className="terminal-quote-cells">
              {group.items.map(([label, value]) => <div key={label}><span>{label}</span><strong>{value}</strong></div>)}
            </div>
          </section>
        ))}
      </div>
    </div>
    <div className="terminal-layout">
      <Panel title="BH98-EQI 指数" subtitle="月度采样聚合 · 季度 OHLC" className="terminal-chart-panel"
        action={<div className="terminal-ranges terminal-ranges--segment" aria-label="图表区间">
          {ranges.map(option => {
            const active = range === option
            return (
              <button className="terminal-button" key={option} type="button" aria-pressed={active} onClick={() => setRange(option)}>
                {active && <motion.span layoutId="terminal-range-bg" className="terminal-range-bg" transition={SPRING_SNAPPY} aria-hidden="true" />}
                <span>{option}</span>
              </button>
            )
          })}
        </div>}>
        <TerminalChart history={history} range={range} />
      </Panel>
      <Panel title="部门价格与劳动价值" subtitle="vₛ × MELT 按当期货币劳动时间表达折算至价格 Pₛ 的货币单位" className="terminal-sectors">
        <div className="terminal-dumbbell-legend" aria-hidden="true">
          <span><i className="dumbbell-anchor-key" /> 劳动价值中枢 vₛ×MELT</span>
          <span><i className="dumbbell-price-key" /> 市场价格 Pₛ（右正溢价 / 左折价）</span>
        </div>
        <div className="terminal-table-scroll">
          <table aria-label="各部门价格与劳动价值">
            <thead><tr>{columns.map(([key, label]) =>
              <th scope="col" key={key} aria-sort={sort.key === key ? sort.descending ? 'descending' : 'ascending' : 'none'}>
                <button type="button" onClick={() => setSort({ key, descending: sort.key === key ? !sort.descending : key !== 'name_zh' })}>
                  {label}{sort.key === key && <span aria-hidden="true">{sort.descending ? ' ↓' : ' ↑'}</span>}
                </button>
              </th>)}</tr></thead>
            <tbody>{sectors.map(sector => {
              const laborValue = nominalLabor(sector)
              const difference = gap(sector, laborValue)
              const offset = Math.max(-44, Math.min(44, (difference / largestGap) * 44))
              const priceX = 56 + offset
              const toneClass = difference < 0 ? 'terminal-down' : difference > 0 ? 'terminal-up' : ''
              return <tr key={sector.index} data-selected={inspected?.index === sector.index} onClick={() => inspectSector(sector.index)}>
                <th scope="row"><button type="button" aria-pressed={inspected?.index === sector.index}
                  onClick={event => { event.stopPropagation(); inspectSector(sector.index) }}>{sector.name_zh}</button></th>
                <td>{fmt(sector.price, 3)}</td>
                <td>{fmt(laborValue, 3)}</td>
                <td className={`terminal-dumbbell-cell ${toneClass}`}>
                  <span>{signed(difference, 3)}</span>
                  <svg className="terminal-dumbbell" viewBox="0 0 112 18" aria-hidden="true">
                    <line className="dumbbell-datum" x1={56} y1={2} x2={56} y2={16} />
                    <line className="dumbbell-stem" x1={56} y1={9} x2={priceX} y2={9} />
                    <circle className="dumbbell-anchor" cx={56} cy={9} r={2.7} />
                    <circle className="dumbbell-price" cx={priceX} cy={9} r={3.2} />
                  </svg>
                </td>
              </tr>
            })}</tbody>
          </table>
        </div>
        {inspected && <SectorInspector key={inspected.index} sector={inspected} policy={snapshot.policy}
          nominalLaborValue={nominalLabor(inspected)}
          expanded={inspectorExpanded}
          toggle={() => setInspectorExpanded(expanded => !expanded)} />}
      </Panel>
    </div>
  </div>
}

