import { SankeyChart } from 'echarts/charts'
import { use } from 'echarts/core'
import { useMemo, useState } from 'react'
import type { ReactNode } from 'react'
import EChart from '../components/EChart'
import { Badge, Button, Empty, Metric } from '../components/ui'
import { useChartColors } from '../lib/chart-colors'
import { fmt, pct, signed } from '../lib/format'
import { mutate, useSession } from '../lib/store'
import type { StateSnapshotDto } from '../lib/types'
import { Meter, SectorSelect } from './CockpitPolicy'

use([SankeyChart])

function Inset({ title, children }: { title: string; children: ReactNode }) {
  return <section className="cockpit-inset"><h3>{title}</h3>{children}</section>
}

function Values({ rows }: { rows: [string, string][] }) {
  return <dl className="cockpit-values">
    {rows.map(([label, value]) => <div key={label}><dt>{label}</dt><dd>{value}</dd></div>)}
  </dl>
}

const departments = [
  ['DeptI', 'I · 生产资料', 'dept_i_share'],
  ['DeptII', 'II · 消费资料', 'dept_ii_share'],
] as const

export function Ledger({ state }: { state: StateSnapshotDto }) {
  const { latest_report: report, ledger, sectors } = state
  const [department, setDepartment] = useState<string>('DeptI')
  const colors = useChartColors()
  const firmDeposits = sectors.reduce((sum, sector) => sum + sector.firm_deposits, 0)
  const claims = useMemo(() => [
    { source: '低 MPC 住户', target: '银行存款', name: '低 MPC 住户存款', value: ledger.hh_low_mpc_deposits },
    { source: '高 MPC 住户', target: '银行存款', name: '高 MPC 住户存款', value: ledger.hh_high_mpc_deposits },
    { source: '企业', target: '银行存款', name: '企业存款合计', value: firmDeposits },
    { source: '政府', target: '银行存款', name: '财政存款', value: ledger.gov_deposits },
    { source: '银行', target: '企业信贷', name: '银行信贷', value: ledger.bank_loans_total },
    { source: '银行', target: '持有国债', name: '银行持有国债', value: ledger.bank_gov_bonds },
    { source: '银行', target: '准备金', name: '银行准备金', value: ledger.bank_reserves },
  ], [ledger, firmDeposits])
  const option = useMemo(() => {
    const links = claims.filter(({ value }) => Number.isFinite(value) && value > 0)
    const sources = [...new Set(links.map(({ source }) => source))]
    const targets = [...new Set(links.map(({ target }) => target))]
    return {
      stateAnimation: { duration: 260, easing: 'cubicOut' as const },
      tooltip: {
        trigger: 'item',
        formatter: (params: { dataType?: string; data?: { name: string; value?: number } }) =>
          params.dataType === 'edge'
            ? (params.data?.name ?? '') + ' · ' + fmt(params.data?.value, 4)
            : params.data?.name ?? '',
      },
      series: [{
        id: 'claims', type: 'sankey', left: 95, right: 80, top: 12, bottom: 12, nodeWidth: 12, nodeGap: 14,
        data: [
          ...sources.map((name) => ({ name, depth: 0, label: { position: 'left' }, itemStyle: { color: colors.blue } })),
          ...targets.map((name) => ({ name, depth: 1, itemStyle: { color: colors.accent } })),
        ],
        links, label: { color: colors.text }, lineStyle: { color: 'source', opacity: 0.45, curveness: 0.45 },
        emphasis: { focus: 'adjacency', lineStyle: { opacity: 0.72 } },
        blur: { itemStyle: { opacity: 0.34 }, lineStyle: { opacity: 0.16 }, label: { opacity: 0.48 } },
      }],
    }
  }, [claims, colors])
  const marxian = report?.marxian
  const finance = report?.finance
  return <>
    <Inset title="Godley–Lavoie 资产负债网络">
      <div className="cockpit-account-status">
        <Badge tone={ledger.exact_conservation_ok ? 'positive' : 'negative'}>
          {ledger.exact_conservation_ok ? '精确守恒' : '守恒检查失败'}
        </Badge>
        <span>净金融资产（i128 原值） <strong>{ledger.net_financial_assets_raw}</strong></span>
      </div>
      <EChart option={option} label="住户、企业、政府与银行金融债权的存量桑基图" height={240} />
      <Values rows={[
        ...claims.map(({ name, value }): [string, string] => [name, fmt(value, 4)]),
        ['银行存款负债', fmt(ledger.bank_deposits_liab, 4)],
        ['政府国债负债', fmt(ledger.gov_bonds_liab, 4)],
        ['银行权益', fmt(ledger.bank_equity, 4)],
        ['银行总资产', fmt(ledger.bank_total_assets, 4)],
        ['累计 NPL 核销', fmt(ledger.cumulative_npl_writeoffs, 4)],
        ['CAR（百分比）', pct(ledger.bank_car)],
        ['Tier-1 杠杆率（权益 / 总资产）', pct(ledger.bank_tier1_leverage_ratio)],
        ['MELT（货币 / 劳动小时）', fmt(report?.melt, 6)],
        ['BH98 真实订单流', fmt(finance?.order_flow, 4)],
        ['BH98 投机换手', fmt(finance?.turnover, 4)],
        ['市场股权（实值）', fmt(report?.market_equity_real, 4)],
        ['重置资本（实值）', fmt(report?.replacement_capital_real, 4)],
        ['上市流通股占比', pct(report?.listed_equity_float_share)],
        ['Tobin’s Q 使用旧存档代理', report?.tobin_q_legacy_fallback ? '是' : '否'],
        ['平均产能利用率', pct(report?.capacity_utilization)],
        ['毛投资 / 资本', pct(report?.gross_investment_rate)],
        ['庞氏融资占比', pct(finance?.minsky_ponzi_share)],
      ]} />
    </Inset>
    <Inset title="部类再生产">
      <div className="cockpit-actions">
        {departments.map(([id, label, key]) => <Button key={id} aria-pressed={id === department}
          onClick={() => setDepartment(id)}>{label} · {pct(marxian?.[key])}</Button>)}
      </div>
      <Meter label="再生产失衡" value={pct(marxian?.reproduction_imbalance)} fraction={marxian?.reproduction_imbalance} />
      <div className="cockpit-table-scroll"><table className="data-table">
        <thead><tr><th scope="col">部门</th><th scope="col">产出</th><th scope="col">需求</th><th scope="col">库存</th></tr></thead>
        <tbody>{sectors.filter((sector) => sector.department === department).map((sector) => <tr key={sector.index}>
          <th scope="row">{sector.name_zh}</th><td>{fmt(sector.output)}</td><td>{fmt(sector.demand)}</td><td>{fmt(sector.inventory)}</td>
        </tr>)}</tbody>
      </table></div>
    </Inset>
    <div className="cockpit-pair">
      <Meter label="TRPF · 一般利润率" value={pct(marxian?.general_profit_rate)} fraction={marxian?.general_profit_rate} tone="positive" />
      <Meter label="OCC · 资本有机构成" value={fmt(marxian?.organic_composition_occ)}
        fraction={marxian == null ? undefined : marxian.organic_composition_occ / 10} />
      <Meter label="Minsky · 庞氏融资" value={pct(finance?.minsky_ponzi_share)} fraction={finance?.minsky_ponzi_share} tone="negative" />
      <Meter label="HHI · 集中度" value={fmt(finance?.hhi_concentration, 4)} fraction={finance?.hhi_concentration} />
    </div>
  </>
}

export function Demographics({ state }: { state: StateSnapshotDto }) {
  const { demographics, ecology, politics } = state.latest_report ?? {}
  return <>
    <p className="cockpit-note">月报提供全国汇总指标。</p>
    <div className="cockpit-pair">
    <Inset title="人口与劳动力">
      <Values rows={[
        ['总人口', fmt(demographics?.total_population)], ['有效劳动力', fmt(demographics?.effective_labor_force)],
        ['抚养比', pct(demographics?.dependency_ratio)],
      ]} />
    </Inset>
    <Inset title="技能与再培训">
      <Values rows={[
        ['技能错配', pct(demographics?.skill_mismatch_index)], ['技能生产率倍数', fmt(demographics?.skill_productivity_mult)],
        ['月度再培训率', pct(demographics?.retraining_rate_monthly)],
      ]} />
    </Inset>
    <Inset title="DSK 碳循环">
      <Values rows={[
        ['温度距平', signed(ecology?.temperature_anomaly_c, 2, ' °C')], ['碳存量', fmt(ecology?.carbon_stock)],
        ['月排放', fmt(ecology?.monthly_emissions)],
      ]} />
      <Meter label="化石能源剩余" value={pct(ecology?.fossil_reserve_ratio)} fraction={ecology?.fossil_reserve_ratio} />
    </Inset>
    <Inset title="SIR 叙事传播">
      <Meter label="囤积叙事" value={pct(politics?.narrative_hoarding)} fraction={politics?.narrative_hoarding} />
      <Meter label="挤兑叙事" value={pct(politics?.narrative_bank_run)} fraction={politics?.narrative_bank_run} tone="negative" />
      <Meter label="政策公信力" value={pct(politics?.policy_credibility)} fraction={politics?.policy_credibility} tone="positive" />
    </Inset>
    </div>
  </>
}

function Feed({ entries, empty }: { entries?: readonly string[]; empty: string }) {
  if (!entries?.length) return <Empty>{empty}</Empty>
  return <ul className="cockpit-feed">{entries.map((entry, index) => <li key={index}>{entry}</li>)}</ul>
}

export function Forensics({ state }: { state: StateSnapshotDto }) {
  const busy = useSession((store) => store.busy)
  const sector = useSession((store) => store.selectedSector)
  const [intensity, setIntensity] = useState('0.8')
  const [memo, setMemo] = useState('')
  const obs = state.latest_obs
  return <>
    <div className="cockpit-pair">
      <Inset title="物理遥测法证">
        <Meter label="Physical Forensic Gap" value={pct(obs?.physical_forensic_gap)} fraction={obs?.physical_forensic_gap} />
        <Values rows={[
          ['用电遥测', fmt(obs?.telemetry_electricity_index)], ['货运遥测', fmt(obs?.telemetry_freight_index)],
        ]} />
      </Inset>
      <Inset title="黑市溢价">
        <Metric label={obs ? 'POMDP · T' + obs.tick : 'POMDP'} value={pct(obs?.black_market_premium)}
          tone={(obs?.black_market_premium ?? 0) > 0 ? 'negative' : undefined} />
      </Inset>
    </div>
    <Inset title="弱信号简报"><Feed entries={obs?.weak_signal_briefs} empty="当前无弱信号简报。" /></Inset>
    <div className="cockpit-pair">
      <Inset title="定向稽查">
        <form className="cockpit-form" onSubmit={(event) => {
          event.preventDefault()
          void mutate('/api/audit', { sector_index: sector, intensity: Number(intensity) }).catch(() => undefined)
        }}>
          <SectorSelect state={state} label="稽查部门" />
          <label className="form-field">稽查强度
            <input required type="number" min={0} max={1} step="any" value={intensity}
              onChange={(event) => setIntensity(event.target.value)} />
          </label>
          <Button variant="primary" type="submit" disabled={Boolean(busy)}>派遣稽查</Button>
        </form>
        <Feed entries={state.audit_history.slice(0, 4)} empty="尚无稽查记录。" />
      </Inset>
      <Inset title="央行前瞻指引">
        <p className="cockpit-note">承诺月度通胀目标</p>
        <div className="cockpit-actions">
          {[0, 0.002, 0.005].map((target) => <Button key={target} disabled={Boolean(busy)}
            onClick={() => void mutate('/api/guidance', { monthly_inflation_target: target }).catch(() => undefined)}>
            {signed(target * 100, 2, '%')}
          </Button>)}
        </div>
      </Inset>
    </div>
    <Inset title="跨期战略备忘录">
      <form className="cockpit-form" onSubmit={(event) => {
        event.preventDefault()
        if (!memo.trim()) return
        void mutate('/api/memo', { note: memo.trim() }).then(() => {
          setMemo((current) => current === memo ? '' : current)
        }).catch(() => undefined)
      }}>
        <textarea aria-label="战略备忘录" rows={3} required value={memo} onChange={(event) => setMemo(event.target.value)}
          placeholder="记录下一期需要复核的信号或政策承诺" />
        <Button variant="primary" type="submit" disabled={Boolean(busy) || !memo.trim()}>写入备忘录</Button>
      </form>
      <Feed entries={obs?.agent_memos} empty="尚无备忘录。" />
    </Inset>
  </>
}
