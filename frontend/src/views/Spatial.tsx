import { useEffect, useState } from 'react'
import type { FormEvent } from 'react'
import { Dices } from 'lucide-react'
import { Badge, Banner, Button, Empty, Panel, Switch } from '../components/ui'
import { fmt, pct, signed } from '../lib/format'
import { errorMessage, mutate, notify, parseWorldSeed, randomWorldSeed, resetWorld, runPilotComparison, useSession, WORLD_SEEDS } from '../lib/store'
import type { PilotComparison } from '../lib/store'
import type { AblationConfig, StateSnapshotDto } from '../lib/types'
import { SupplyMatrix } from '../components/SupplyMatrix'
import SpatialMap from './SpatialMap'
import './spatial.css'

const MECHANISMS: [keyof AblationConfig, string, string][] = [
  ['enable_reform_costs', '制度改革成本', '财政支出与重组扰动'],
  ['enable_downward_wage_rigidity', '工资向下刚性', '抑制名义工资下调'],
  ['enable_endogenous_bank_credit', '内生银行信贷', '贷款派生存款'],
  ['enable_workplace_democracy_tfp', '车间民主与 TFP', '基层参与促进生产率'],
  ['enable_capital_deepening_trpf', '资本深化与 TRPF', '资本结构与利润率演化'],
  ['enable_financial_accelerator', '金融加速器', '资产估值与融资反馈'],
  ['enable_demographics', 'Leslie 人口动态', '年龄结构与有效劳动力'],
  ['enable_ecology', 'DSK 气候与资源', '碳积累、气候损害与储量'],
  ['enable_politics', '政治稳定与叙事', '政策信誉、怨愤与舆情反馈'],
]

const REPORT_ROWS = [
  { label: '观测名义 GDP', key: 'mean_observed_gdp', percentage: false },
  { label: '观测短缺率', key: 'mean_observed_shortage', percentage: true },
  { label: '观测月度通胀', key: 'mean_observed_inflation', percentage: true },
] as const

function PilotResult({ result }: { result: PilotComparison }) {
  const { baseline, intervention, seed, tick } = result
  return <div className="spatial-result">
    <div className="spatial-result-heading">
      <strong>{intervention.sector_name_zh}</strong>
      <Badge tone="accent">#{seed} · T{tick} · {intervention.horizon_ticks} 期</Badge>
    </div>
    <div className="spatial-table-scroll"><table className="data-table">
      <thead><tr><th scope="col">期间均值</th><th scope="col">A 基线</th><th scope="col">B 干预</th><th scope="col">差值</th></tr></thead>
      <tbody>{REPORT_ROWS.map(({ label, key, percentage }) => {
        const format = percentage ? pct : fmt
        const delta = intervention[key] - baseline[key]
        return <tr key={key}><th scope="row">{label}</th><td>{format(baseline[key])}</td>
          <td>{format(intervention[key])}</td><td>{percentage ? signed(delta * 100, 2, ' pp') : signed(delta)}</td></tr>
      })}</tbody>
    </table></div>
    <p>两组试点从同一世界状态分别运行。差值包含政策干预和 POMDP 观测噪声。</p>
  </div>
}

let lastComparison: PilotComparison | null = null

function Lab({ snapshot }: { snapshot: StateSnapshotDto }) {
  const busy = useSession((state) => state.busy)
  const selectedSector = useSession((state) => state.selectedSector)
  const selectSector = useSession((state) => state.selectSector)
  const [admin, setAdmin] = useState('0.68')
  const [telemetry, setTelemetry] = useState('0.045')
  const [running, setRunning] = useState(false)
  const [result, setResult] = useState(lastComparison)
  const [pilotError, setPilotError] = useState('')
  const [seedDraft, setSeedDraft] = useState(String(snapshot.world_seed))
  useEffect(() => {
    setSeedDraft(String(snapshot.world_seed))
  }, [snapshot.world_seed])
  const count = MECHANISMS.filter(([key]) => snapshot.ablation[key]).length
  const currentResult = result?.seed === snapshot.world_seed && snapshot.last_pilot ? result : null

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (busy || running || !snapshot.sectors[selectedSector]) return
    setPilotError('')
    setRunning(true)
    try {
      const next = await runPilotComparison({
        sector_index: selectedSector, horizon_ticks: 6,
        ...(admin !== '' ? { admin_price_override: Number(admin) } : {}),
        ...(telemetry !== '' ? { telemetry_override: Number(telemetry) } : {}),
      })
      lastComparison = next
      setResult(next)
    } catch (error) {
      setPilotError(errorMessage(error))
    } finally {
      setRunning(false)
    }
  }

  async function selectSeed(seed: number) {
    try {
      await resetWorld(seed)
      lastComparison = null
      setResult(null)
      setPilotError('')
    } catch {
      // The shared mutation handler reports the server error.
    }
  }

  return <aside className="spatial-stack" aria-label="空间实验室">
    <Panel title="机制消融" subtitle="切换当前世界中的结构机制" action={<Badge tone="accent">{count} / {MECHANISMS.length} 启用</Badge>}>
      <div className="spatial-switches">{MECHANISMS.map(([key, label, description]) => <label className="spatial-switch" key={key}>
        <span><strong>{label}</strong><small>{description}</small></span>
        <Switch checked={snapshot.ablation[key]} disabled={!!busy}
          aria-label={label}
          onCheckedChange={(enabled) => {
            void mutate('/api/ablation', (state) => ({ ablation: { ...state.ablation, [key]: enabled } })).catch(() => undefined)
          }} />
      </label>)}</div>
      <div className="spatial-seeds">
        <div className="spatial-seed-heading"><strong>重置世界</strong><Badge>种子 #{snapshot.world_seed}</Badge></div>
        <div className="spatial-inline" role="group" aria-label="按种子重置世界">
          {WORLD_SEEDS.map((seed) => <Button key={seed} disabled={!!busy} onClick={() => { void selectSeed(seed) }}>#{seed}</Button>)}
        </div>
        <form
          className="spatial-seed-form"
          onSubmit={(event) => {
            event.preventDefault()
            if (busy) return
            const parsed = parseWorldSeed(seedDraft)
            if (parsed === null) {
              notify('请输入非负整数作为世界种子', 'error')
              setSeedDraft(String(snapshot.world_seed))
              return
            }
            void selectSeed(parsed)
          }}
        >
          <div className="spatial-seed-input">
            <span aria-hidden>#</span>
            <input
              type="text"
              inputMode="numeric"
              aria-label="自定义世界种子"
              placeholder="自定义种子"
              disabled={!!busy}
              value={seedDraft}
              onChange={(event) => setSeedDraft(event.target.value)}
            />
          </div>
          <Button type="submit" disabled={!!busy || parseWorldSeed(seedDraft) === null}>应用</Button>
          <Button
            type="button"
            variant="ghost"
            className="icon-button"
            disabled={!!busy}
            aria-label="随机世界种子"
            title="随机种子并重置"
            onClick={() => { void selectSeed(randomWorldSeed(snapshot.world_seed)) }}
          >
            <Dices size={14} aria-hidden />
          </Button>
        </form>
      </div>
    </Panel>
    <Panel title="政策试点沙箱" subtitle="对同一快照进行基线与干预实验" action={<Badge>6 期 · A/B</Badge>}>
      <form className="spatial-pilot-form" onSubmit={(event) => { void submit(event) }}>
        <label className="form-field">试点部门
          <select value={selectedSector} onChange={(event) => selectSector(Number(event.target.value))}>
            {snapshot.sectors.map(({ name_zh }, index) => <option key={index} value={index}>{name_zh}</option>)}
          </select>
        </label>
        <div className="spatial-pilot-fields">
          <label className="form-field">行政定价权重<input type="number" min="0" max="1" step="0.001" value={admin} onChange={(event) => setAdmin(event.target.value)} /></label>
          <label className="form-field">遥测投资占比<input type="number" min="0" max="0.08" step="0.001" value={telemetry} onChange={(event) => setTelemetry(event.target.value)} /></label>
        </div>
        <small>留空时沿用当前政策值。</small>
        <Button type="submit" variant="primary" disabled={!!busy || running || !snapshot.sectors.length}>{running ? '运行对照中…' : '运行六期 A/B 试点'}</Button>
      </form>
      {pilotError && <Banner>{pilotError}</Banner>}
      <div aria-live="polite">{currentResult ? <PilotResult result={currentResult} /> : <Empty>运行后查看两组期间均值与差值。</Empty>}</div>
    </Panel>
  </aside>
}

export default function Spatial() {
  const snapshot = useSession((state) => state.snapshot)
  if (!snapshot) return <Empty>等待空间遥测快照。</Empty>
  return <div className="spatial-workbench">
    <SpatialMap regions={snapshot.regions} corridors={snapshot.corridors} />
    <SupplyMatrix sectors={snapshot.sectors} a_matrix={snapshot.a_matrix} />
    <Lab snapshot={snapshot} />
  </div>
}
