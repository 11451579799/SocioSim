import { SankeyChart } from 'echarts/charts'
import { use } from 'echarts/core'
import { useCallback, useMemo, useState } from 'react'
import type { ReactNode } from 'react'
import EChart from '../components/EChart'
import type { ChartHoverEvent } from '../components/EChart'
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

type SfcRowKey = 'deposits' | 'loans' | 'bonds' | 'reserves' | 'equity'

const ROW_NOTES: Record<SfcRowKey, string> = {
  deposits: '银行存款恒等式：住户、企业与财政存款之和等于商业银行存款负债（+ 跨境存款），跨部门加总严格抵消为 0。',
  loans: '银行信贷恒等式：商业银行持有的企业贷款债权与企业部门银行贷款负债一一对应、等额反向。',
  bonds: '政府国债恒等式：政府发行的国债负债由商业银行与中央银行全额承接，资产与负债行和恒为 0。',
  reserves: '准备金恒等式：商业银行在央行的法定与超额准备金资产，严格等于中央银行的准备金负债。',
  equity: '银行权益缓冲：商业银行总资产减去存款与同业负债即为资本权益，用于吸收不良贷款核销冲击。',
}

const NODE_TO_ROW: Record<string, SfcRowKey> = {
  '低 MPC 住户': 'deposits',
  '高 MPC 住户': 'deposits',
  '企业存款': 'deposits',
  '国库 TGA': 'deposits',
  '国外存款': 'deposits',
  '商业银行枢纽': 'deposits',
  '银行资本权益': 'equity',
  '央行 LOLR': 'reserves',
  '企业信贷': 'loans',
  '持有国债': 'bonds',
  '央行准备金': 'reserves',
}

const ROW_TO_NODE: Record<SfcRowKey, string> = {
  deposits: '商业银行枢纽',
  loans: '企业信贷',
  bonds: '持有国债',
  reserves: '央行准备金',
  equity: '银行资本权益',
}

function signedCell(value: number) {
  if (!Number.isFinite(value) || Math.abs(value) < 0.0005) {
    return { text: '—', tone: 'muted' as const }
  }
  return {
    text: (value > 0 ? '+' : '−') + fmt(Math.abs(value), 2),
    tone: value > 0 ? ('positive' as const) : ('negative' as const),
  }
}

export function Ledger({ state }: { state: StateSnapshotDto }) {
  const { latest_report: report, ledger, sectors } = state
  const [department, setDepartment] = useState<string>('DeptI')
  const [activeRow, setActiveRow] = useState<SfcRowKey | null>(null)
  const colors = useChartColors()
  const isDaylight = useSession((s) => s.theme === 'daylight')
  const firmDeposits = sectors.reduce((sum, sector) => sum + sector.firm_deposits, 0)
  const hhDeposits = ledger.hh_low_mpc_deposits + ledger.hh_high_mpc_deposits
  const treasuryTga = ledger.treasury_tga ?? report?.treasury_tga ?? ledger.gov_deposits
  const privateM1 = ledger.private_money_supply_m1 ?? report?.private_money_supply_m1 ?? (hhDeposits + firmDeposits)
  const domesticDeposits = hhDeposits + firmDeposits + treasuryTga
  const rowDeposits = Math.max(0, ledger.bank_deposits_liab - domesticDeposits)
  const bankEquity = Math.max(0, ledger.bank_equity)
  const bankAssets = ledger.bank_total_assets ?? (ledger.bank_reserves + ledger.bank_loans_total + ledger.bank_gov_bonds)
  const lolrFunding = Math.max(0, bankAssets - ledger.bank_deposits_liab - bankEquity)
  const cbGovBonds = ledger.cb_gov_bonds ?? (ledger.gov_bonds_liab - ledger.bank_gov_bonds)

  const claims = useMemo(() => {
    const raw = [
      { source: '低 MPC 住户', target: '商业银行枢纽', name: '低 MPC 住户存款', value: ledger.hh_low_mpc_deposits, rowKey: 'deposits' as const },
      { source: '高 MPC 住户', target: '商业银行枢纽', name: '高 MPC 住户存款', value: ledger.hh_high_mpc_deposits, rowKey: 'deposits' as const },
      { source: '企业存款', target: '商业银行枢纽', name: '企业存款合计', value: firmDeposits, rowKey: 'deposits' as const },
      { source: '国库 TGA', target: '商业银行枢纽', name: '国库 TGA（财政存款）', value: treasuryTga, rowKey: 'deposits' as const },
      ...(rowDeposits > 1e-4 ? [{ source: '国外存款', target: '商业银行枢纽', name: '国外存款', value: rowDeposits, rowKey: 'deposits' as const }] : []),
      ...(bankEquity > 1e-4 ? [{ source: '银行资本权益', target: '商业银行枢纽', name: '银行资本权益', value: bankEquity, rowKey: 'equity' as const }] : []),
      ...(lolrFunding > 1e-4 ? [{ source: '央行 LOLR', target: '商业银行枢纽', name: '央行流动性支持', value: lolrFunding, rowKey: 'reserves' as const }] : []),
      { source: '商业银行枢纽', target: '企业信贷', name: '企业银行信贷', value: ledger.bank_loans_total, rowKey: 'loans' as const },
      { source: '商业银行枢纽', target: '持有国债', name: '银行持有国债', value: ledger.bank_gov_bonds, rowKey: 'bonds' as const },
      { source: '商业银行枢纽', target: '央行准备金', name: '央行准备金', value: ledger.bank_reserves, rowKey: 'reserves' as const },
    ]
    return raw.filter(({ value }) => Number.isFinite(value) && value > 0)
  }, [ledger, firmDeposits, treasuryTga, rowDeposits, bankEquity, lolrFunding])

  const option = useMemo(() => {
    const leftNames = new Set(claims.filter(c => c.target === '商业银行枢纽').map(c => c.source))
    const rightNames = new Set(claims.filter(c => c.source === '商业银行枢纽').map(c => c.target))
    const rightColors: Record<string, string> = {
      '企业信贷': colors.positive,
      '持有国债': colors.accent,
      '央行准备金': colors.violet,
    }
    return {
      stateAnimation: { duration: 260, easing: 'cubicOut' as const },
      tooltip: {
        trigger: 'item',
        formatter: (params: { dataType?: string; data?: { name?: string; value?: number } }) =>
          params.dataType === 'edge'
            ? (params.data?.name ?? '') + ' · ' + fmt(params.data?.value, 4)
            : params.data?.name ?? '',
      },
      series: [{
        id: 'claims', type: 'sankey', left: 96, right: 82, top: 14, bottom: 14, nodeWidth: 12, nodeGap: 12,
        draggable: false,
        data: [
          ...[...leftNames].map((name) => ({
            name, depth: 0, label: { position: 'left' },
            itemStyle: { color: name === '银行资本权益' ? colors.secondary : colors.blue },
          })),
          { name: '商业银行枢纽', depth: 1, label: { position: 'top' }, itemStyle: { color: colors.accent } },
          ...[...rightNames].map((name) => ({
            name, depth: 2, label: { position: 'right' },
            itemStyle: { color: rightColors[name] ?? colors.accent },
          })),
        ],
        links: claims,
        label: { color: colors.text, fontSize: 11 },
        lineStyle: { color: 'gradient', opacity: isDaylight ? 0.34 : 0.44, curveness: 0.48 },
        emphasis: { focus: 'adjacency', lineStyle: { opacity: isDaylight ? 0.68 : 0.78 } },
        blur: { itemStyle: { opacity: 0.28 }, lineStyle: { opacity: 0.12 }, label: { opacity: 0.44 } },
      }],
    }
  }, [claims, colors, isDaylight])

  const handleSankeyHover = useCallback((event: ChartHoverEvent | null) => {
    if (!event) {
      setActiveRow(null)
      return
    }
    const rowKey = event.data?.rowKey
    if (typeof rowKey === 'string' && rowKey in ROW_NOTES) {
      setActiveRow(rowKey as SfcRowKey)
      return
    }
    const name = event.name ?? (typeof event.data?.name === 'string' ? event.data.name : undefined)
    setActiveRow(name && name in NODE_TO_ROW ? NODE_TO_ROW[name] : null)
  }, [])

  const matrixRows = useMemo(() => {
    const rows: {
      key: SfcRowKey
      label: string
      cells: [number, number, number, number, number]
    }[] = [
      {
        key: 'deposits',
        label: '银行存款',
        cells: [hhDeposits, firmDeposits, treasuryTga, -ledger.bank_deposits_liab, rowDeposits > 1e-4 ? rowDeposits : 0],
      },
      {
        key: 'loans',
        label: '银行信贷',
        cells: [0, -ledger.bank_loans_total, 0, ledger.bank_loans_total, 0],
      },
      {
        key: 'bonds',
        label: '政府国债',
        cells: [0, 0, -ledger.gov_bonds_liab, ledger.bank_gov_bonds, cbGovBonds],
      },
      {
        key: 'reserves',
        label: '央行准备金',
        cells: [0, 0, 0, ledger.bank_reserves, -ledger.bank_reserves],
      },
    ]
    if (lolrFunding > 1e-4) {
      rows.push({
        key: 'reserves',
        label: '央行 LOLR',
        cells: [0, 0, 0, -lolrFunding, lolrFunding],
      })
    }
    return rows
  }, [hhDeposits, firmDeposits, treasuryTga, ledger, rowDeposits, cbGovBonds, lolrFunding])

  const columnSums = useMemo(() => {
    const sums: [number, number, number, number, number] = [0, 0, 0, 0, 0]
    for (const row of matrixRows) {
      for (let i = 0; i < 5; i++) sums[i] += row.cells[i]
    }
    return sums
  }, [matrixRows])

  const marxian = report?.marxian
  const finance = report?.finance
  const conserved = ledger.exact_conservation_ok && ledger.net_financial_assets_raw === '0'
  return <>
    <Inset title="Godley–Lavoie 闭环网络与复式矩阵">
      <div className="cockpit-account-status">
        <Badge tone={ledger.exact_conservation_ok ? 'positive' : 'negative'}>
          {ledger.exact_conservation_ok ? '精确守恒' : '守恒检查失败'}
        </Badge>
        <span>净金融资产（i128 原值） <strong className="mono">{ledger.net_financial_assets_raw}</strong></span>
        <span>私营 M1（住户 + 企业） <strong className="mono">{fmt(privateM1)}</strong></span>
        <span>国库 TGA（财政存款） <strong className="mono">{fmt(treasuryTga)}</strong></span>
        <span>本月国债净发行 <strong className="mono">{signed(report?.net_gov_bond_issuance, 2)}</strong></span>
      </div>
      <EChart
        option={option}
        label="住户、企业、政府与商业银行资产负债的三列闭环桑基图"
        height={244}
        onHover={handleSankeyHover}
        highlightName={activeRow ? ROW_TO_NODE[activeRow] : null}
      />
      <div className="cockpit-table-scroll">
        <table className="sfc-matrix" aria-label="Godley–Lavoie 部门资产负债复式平衡表">
          <thead>
            <tr>
              <th scope="col">金融工具</th>
              <th scope="col">住户</th>
              <th scope="col">企业</th>
              <th scope="col">政府</th>
              <th scope="col">商业银行</th>
              <th scope="col">央行 / 其他</th>
              <th scope="col">行和 Σ</th>
            </tr>
          </thead>
          <tbody>
            {matrixRows.map((row) => {
              const rowSum = row.cells.reduce((acc, v) => acc + v, 0)
              const sumFmt = signedCell(rowSum)
              return (
                <tr
                  key={row.label}
                  data-active={activeRow === row.key || undefined}
                  tabIndex={0}
                  onMouseEnter={() => setActiveRow(row.key)}
                  onMouseLeave={() => setActiveRow(null)}
                  onFocus={() => setActiveRow(row.key)}
                  onBlur={() => setActiveRow(null)}
                >
                  <th scope="row">{row.label}</th>
                  {row.cells.map((val, idx) => {
                    const cell = signedCell(val)
                    return <td key={idx} className={cell.tone !== 'muted' ? `text-${cell.tone}` : 'sfc-cell-zero'}>{cell.text}</td>
                  })}
                  <td className="sfc-cell-sum">{Math.abs(rowSum) < 0.005 ? '0.00' : sumFmt.text}</td>
                </tr>
              )
            })}
          </tbody>
          <tfoot>
            <tr
              data-active={activeRow === 'equity' || undefined}
              onMouseEnter={() => setActiveRow('equity')}
              onMouseLeave={() => setActiveRow(null)}
            >
              <th scope="row">净金融头寸</th>
              {columnSums.map((val, idx) => {
                const cell = signedCell(val)
                return <td key={idx} className={cell.tone !== 'muted' ? `text-${cell.tone}` : 'sfc-cell-zero'}>{cell.text}</td>
              })}
              <td className={conserved ? 'text-positive' : 'text-negative'}>
                {conserved ? '0_i128' : `${ledger.net_financial_assets_raw}_i128`}
              </td>
            </tr>
          </tfoot>
        </table>
      </div>
      {activeRow && (
        <p className="sfc-matrix-caption" role="status">{ROW_NOTES[activeRow]}</p>
      )}
      <details className="cockpit-details">
        <summary>资本充足与估值核算明细（CAR · MELT · Tobin’s Q）</summary>
        <Values rows={[
          ['私营 M1（住户 + 企业）', fmt(privateM1, 4)],
          ['国库 TGA（财政存款）', fmt(treasuryTga, 4)],
          ['本月国债净发行', signed(report?.net_gov_bond_issuance, 4)],
          ['央行持有国债', fmt(cbGovBonds, 4)],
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
      </details>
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
