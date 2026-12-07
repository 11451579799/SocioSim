import * as Tabs from '@radix-ui/react-tabs'
import { motion } from 'motion/react'
import { useEffect, useState } from 'react'
import { MorphTabList } from '../components/MorphTabs'
import { Badge, Banner, Button, Empty, Metric, Panel } from '../components/ui'
import { fmt, pct, signed } from '../lib/format'
import { SPRING_SNAPPY } from '../lib/morph'
import { errorMessage, query, useSession } from '../lib/store'
import { getAiProvider, getDebugLogs, setDebugLogging } from '../lib/api'
import type { AiProviderStatus, ArenaResult, DebugLogsDto, ExogenousShock, StateSnapshotDto } from '../lib/types'
import { ArenaCharts } from './ArenaCharts'
import ArenaSql from './ArenaSql'
import AiTakeover from './AiTakeover'
import { AiProviderSettings } from './AiProviderSettings'
import IrfCompare from './IrfCompare'
import BenchCompare from './BenchCompare'
import './Arena.css'

type WorkbenchMode = 'classic' | 'custom' | 'takeover'

function Replay({ snapshot }: { snapshot: StateSnapshotDto | null | undefined }) {
  const [selectedTick, selectTick] = useState<number>()
  const reports = snapshot?.report_history ?? []
  const lastIndex = reports.length - 1
  const index = selectedTick === undefined ? lastIndex : reports.findIndex(({ tick }) => tick === selectedTick)
  const activeIndex = index < 0 ? lastIndex : index
  const report = reports[activeIndex]
  const current = report?.tick === snapshot?.tick
  const ledger = current ? snapshot?.ledger : undefined
  const tick = snapshot?.tick
  useEffect(() => {
    if (selectedTick !== undefined && (tick === undefined || selectedTick > tick)) selectTick(undefined)
  }, [tick, selectedTick])

  return <Panel title="历史账本回溯" action={report && <Badge tone="accent">T{report.tick}</Badge>}>
    {report ? <div className="arena-stack">
      <input aria-label="历史推演月份" aria-valuetext={'T' + report.tick} type="range" min={0} max={lastIndex} value={activeIndex}
        disabled={lastIndex < 1} onChange={(event) => {
          const position = Number(event.currentTarget.value)
          selectTick(position === lastIndex ? undefined : reports[position].tick)
        }} />
      <div className="arena-card-head">
        <span className="arena-note">T{reports[0].tick} – T{reports[lastIndex].tick}</span>
        <Button disabled={activeIndex === lastIndex} onClick={() => selectTick(undefined)}>回到最新期</Button>
      </div>
      <h3>宏观实况</h3>
      <div className="arena-metrics">
        <Metric label="实际 GDP" value={fmt(report.real_gdp)} />
        <Metric label="名义 GDP" value={fmt(report.nominal_gdp)} />
        <Metric label="月度通胀" value={signed(report.inflation_monthly * 100) + '%'} />
        <Metric label="短缺率" value={pct(report.shortage_ratio)} />
        <Metric label="社会稳定" value={pct(report.politics.social_stability_index)} />
        <Metric label="利润率" value={pct(report.marxian.general_profit_rate)} />
      </div>
      <h3>{ledger ? '当前 SFC 账本' : '历史金融摘要'}</h3>
      <div className="arena-metrics">
        <Metric label="M1 货币存量" value={fmt(report.money_supply_m1)} />
        <Metric label="国债 / 年化 GDP" value={pct(report.gov_debt_to_gdp_annual)} />
        <Metric label="资本充足率 CAR" value={pct(report.bank_car)} />
        <Metric label="流动性覆盖率 LCR" value={pct(report.bank_lcr)} />
        {ledger && <>
          <Metric label="银行贷款" value={fmt(ledger.bank_loans_total)} />
          <Metric label="银行权益" value={fmt(ledger.bank_equity)} />
          <Metric label="净金融资产 i128" value={ledger.net_financial_assets_raw} />
        </>}
      </div>
      <p className="arena-note">滑块覆盖已有实况。逐账户账本来自当前快照，预测月份尚无报告。</p>
    </div> : <Empty>等待主仿真的历史报告。</Empty>}
  </Panel>
}

function DebugTrace() {
  const [trace, setTrace] = useState<DebugLogsDto>({ enabled: false, rows: [] })
  const [search, setSearch] = useState('')
  const [pending, setPending] = useState(false)
  const [problem, setProblem] = useState<string>()
  async function refresh() {
    try { setTrace(await getDebugLogs()); setProblem(undefined) }
    catch (error) { setProblem(errorMessage(error)) }
  }
  useEffect(() => { void refresh() }, [])
  const rows = trace.rows.filter(row => !search || Object.values(row).some(value => String(value).toLowerCase().includes(search.toLowerCase())))
  async function toggle(enabled: boolean) {
    setPending(true); setProblem(undefined)
    try { setTrace(await setDebugLogging(enabled)) }
    catch (error) { setProblem(errorMessage(error)) }
    finally { setPending(false) }
  }
  function download() {
    const blob = new Blob([JSON.stringify(trace, null, 2)], { type: 'application/json' })
    const url = URL.createObjectURL(blob)
    const link = document.createElement('a'); link.href = url; link.download = 'socio-sim-debug-logs.json'; link.click()
    URL.revokeObjectURL(url)
  }
  return <Panel title="结构诊断日志" subtitle="每期宏观、金融与 BH98 真实订单流 · i128 原值以十进制字符串保存"
    action={<Badge tone={trace.enabled ? 'positive' : undefined}>{trace.enabled ? '记录中' : '已关闭'}</Badge>}>
    <div className="arena-stack">
      <div className="arena-controls">
        <Button variant="primary" disabled={pending} onClick={() => void toggle(!trace.enabled)}>{trace.enabled ? '停止记录并清空' : '开始记录'}</Button>
        <Button onClick={() => void refresh()}>刷新</Button>
        <Button disabled={!trace.rows.length} onClick={download}>下载 JSON</Button>
        <label className="arena-field">搜索日志<input value={search} onChange={event => setSearch(event.currentTarget.value)} placeholder="tick、指标或金额" /></label>
        <span className="arena-note">显示 {rows.length} / {trace.rows.length} 期</span>
      </div>
      {problem && <Banner>{problem}</Banner>}
      {rows.length ? <div className="arena-table" tabIndex={0}><table aria-label="结构诊断日志">
        <thead><tr>{['tick','real_gdp','nominal_gdp','cpi','capital_stock','depreciation','net_investment','climate_damage_mult','car_numerator','car_rwa','car','melt','fundamental_value','stock_index','chartist_share','order_flow','turnover','mean_efp','ponzi_share','net_financial_assets_raw'].map(field => <th key={field}>{field}</th>)}</tr></thead>
        <tbody>{rows.map(row => <tr key={row.tick}>{Object.values(row).map((value, index) => <td key={index}>{String(value)}</td>)}</tr>)}</tbody>
      </table></div> : <Empty>{trace.enabled ? '等待下一个 tick 写入诊断。' : '诊断记录默认关闭；开启后开始收集每期数据。'}</Empty>}
    </div>
  </Panel>
}

export default function Arena() {
  const snapshot = useSession((state) => state.snapshot)
  const busy = useSession((state) => state.busy)
  const [workbenchMode, setWorkbenchMode] = useState<WorkbenchMode>('classic')
  const [ticks, setTicks] = useState(120)
  const [shock, setShock] = useState<ExogenousShock | ''>('')
  const [running, setRunning] = useState(false)
  const [result, setResult] = useState<ArenaResult>()
  const [problem, setProblem] = useState<string>()
  const [provider, setProvider] = useState<AiProviderStatus>()
  const [providerIssue, setProviderIssue] = useState<string>()
  const [providerLoad, setProviderLoad] = useState(0)
  const configuredModel = provider?.configured ? provider.model : undefined
  const context = result?.context
  const schoolLabel = (id: string | null | undefined) => snapshot?.economic_schools?.find(school => school.id === id)?.label_zh
    ?? id ?? '自定义经济闭合'
  const pastContext = context && snapshot && (
    context.world_seed !== snapshot.world_seed || context.start_tick !== snapshot.tick ||
    context.economic_school !== (snapshot.active_economic_school ?? null) ||
    context.institutions.collective_rent_sharing !== (snapshot.institutions?.collective_rent_sharing ?? 0) ||
    JSON.stringify(context.world_physics) !== JSON.stringify(snapshot.world_physics)
  )

  useEffect(() => {
    const controller = new AbortController()
    void getAiProvider(controller.signal)
      .then(value => { if (!controller.signal.aborted) setProvider(value) })
      .catch(error => { if (!controller.signal.aborted) setProviderIssue(errorMessage(error)) })
    return () => controller.abort()
  }, [providerLoad])

  async function runArena() {
    if (running || !snapshot) return
    setRunning(true)
    setProblem(undefined)
    try {
      setResult(await query('/api/arena', { ticks, ...(shock ? { shock } : {}) }))
    } catch (error) {
      setProblem(errorMessage(error))
    } finally {
      setRunning(false)
    }
  }

  const workbenchSubtitle = workbenchMode === 'classic'
    ? '从当前世界状态与物理规则出发，在隔离分支对比市场基准、OGAS LP 与社会民主政策。'
    : workbenchMode === 'custom'
      ? '自由组合三方参赛策略（支持多 LLM 模型对战、HiGHS OGAS、Market、社会民主），在隔离分支公平对照。'
      : '由模型按设定周期观测并直接接管主仿真政策，实时追踪推理过程与工具调用。'

  return <div className="arena-view">
    <Tabs.Root defaultValue="arena">
      <div className="arena-top-row">
        <MorphTabList aria-label="竞技与反事实分析模式">
          <Tabs.Trigger className="subtab" value="arena">制度竞技与 AI 对照</Tabs.Trigger>
          <Tabs.Trigger className="subtab" value="bench">Benchmark 天梯与历史验证</Tabs.Trigger>
          <Tabs.Trigger className="subtab" value="irf">反事实差分 (IRF)</Tabs.Trigger>
        </MorphTabList>
        {snapshot && (
          <div className="arena-world-meta" aria-label="当前世界开局读数">
            <span className="mono">#{snapshot.world_seed} · T{snapshot.tick}</span>
            <span className="arena-meta-sep" aria-hidden="true">·</span>
            <span>{schoolLabel(snapshot.active_economic_school)}</span>
            <span className="arena-meta-sep" aria-hidden="true">·</span>
            <span>{snapshot.world_physics.asset_based_payroll_credit ? '资产与资本约束工资授信' : '常规工资授信'}</span>
            <span className="arena-meta-sep" aria-hidden="true">·</span>
            <span>分红上限 {pct(snapshot.institutions?.collective_rent_sharing ?? 0, 0)}</span>
          </div>
        )}
      </div>

      <Tabs.Content className="subtab-content" value="arena">
        <div className="arena-stack">
          <section className="arena-command-card" aria-label="制度竞技与 AI 政策对照">
            <div className="arena-command-head">
              <div className="arena-command-title">
                <h2>制度竞技与 AI 政策对照</h2>
                <p>{workbenchSubtitle}</p>
              </div>
              <div className="arena-controls arena-segment arena-segment--fluid" role="group" aria-label="竞技与接管模式">
                {([
                  ['classic', '经典三方竞技'],
                  ['custom', '自定义三方对照 (含多 LLM)'],
                  ['takeover', 'AI 实时接管'],
                ] as const).map(([id, label]) => (
                  <Button key={id} aria-pressed={workbenchMode === id} onClick={() => setWorkbenchMode(id)}>
                    {workbenchMode === id && (
                      <motion.span layoutId="arena-mode-bg" className="arena-segment-bg" transition={SPRING_SNAPPY} aria-hidden="true" />
                    )}
                    <span>{label}</span>
                  </Button>
                ))}
              </div>
            </div>

            {workbenchMode === 'classic' ? (
              <div className="arena-toolbar-row">
                <div className="arena-controls arena-segment arena-segment--fluid" role="group" aria-label="竞技期数">
                  {[60, 120, 240].map((horizon) => (
                    <Button key={horizon} disabled={running} aria-pressed={horizon === ticks} onClick={() => setTicks(horizon)}>
                      {horizon === ticks && (
                        <motion.span layoutId="arena-horizon-bg" className="arena-segment-bg" transition={SPRING_SNAPPY} aria-hidden="true" />
                      )}
                      <span>{horizon} 期</span>
                    </Button>
                  ))}
                </div>
                <label className="arena-inline-field">
                  <span>冲击情景</span>
                  <select value={shock} disabled={running} onChange={(event) => {
                    const next = snapshot?.shock_options.find(({ id }) => id === event.currentTarget.value)
                    setShock(next?.id ?? '')
                  }}>
                    <option value="">沿用主仿真冲击</option>
                    {snapshot?.shock_options.map(({ id, label_zh }) => <option key={id} value={id}>{label_zh}</option>)}
                  </select>
                </label>
                <div className="arena-toolbar-spacer" />
                <Button variant="primary" disabled={running || !!busy || !snapshot} onClick={() => void runArena()}>
                  {running ? '推演中…' : '启动竞技'}
                </Button>
              </div>
            ) : (
              <div className="arena-embedded-body">
                <AiTakeover
                  embedded
                  configuredModel={configuredModel}
                  controlledMode={workbenchMode === 'custom' ? 'arena' : 'takeover'}
                />
              </div>
            )}
          </section>

          {workbenchMode === 'classic' && (
            <>
              {problem && <Banner>{problem}</Banner>}
              {context && (
                <div className="arena-result-context" data-stale={Boolean(pastContext)}>
                  <span className="arena-context-dot" aria-hidden="true" />
                  <strong className="mono">
                    {pastContext ? '冻结上下文' : '本轮结果'} · #{context.world_seed} · T{context.start_tick}
                    {result ? ` · ${result.market.ticks}期` : ''}
                  </strong>
                  <span className="arena-meta-sep" aria-hidden="true">·</span>
                  <span>{schoolLabel(context.economic_school)}</span>
                  <span className="arena-meta-sep" aria-hidden="true">·</span>
                  <span>{context.world_physics.asset_based_payroll_credit ? '资产与资本约束工资授信' : '常规工资授信'}</span>
                  <span className="arena-meta-sep" aria-hidden="true">·</span>
                  <span>{`分红上限 ${pct(context.institutions.collective_rent_sharing, 0)}`}</span>
                  {context.shock_start_tick !== null && (
                    <>
                      <span className="arena-meta-sep" aria-hidden="true">·</span>
                      <span>
                        {snapshot?.shock_options.find(option => option.id === context.shock)?.label_zh ?? context.shock}
                        {context.shock_duration > 0 && ` (T${context.shock_start_tick} 起 ${context.shock_duration} 月)`}
                      </span>
                    </>
                  )}
                </div>
              )}
              {result && !context && <Banner tone="warning">此轮响应未返回起始世界与物理规则上下文，曲线照常展示，但无法确认开局条件。</Banner>}
              {result ? <ArenaCharts result={result} /> : <Empty>{running ? '正在生成三组推演轨迹。' : '选择期数和冲击情景后启动竞技。'}</Empty>}
            </>
          )}

          <Replay key={snapshot?.world_seed} snapshot={snapshot} />

          <AiProviderSettings provider={provider} issue={providerIssue} onChange={setProvider} onRetry={() => {
            setProviderIssue(undefined)
            setProviderLoad(attempt => attempt + 1)
          }} />

          <details className="arena-dev-section">
            <summary>
              <span>开发者工具 · SQL 查询与底层结构诊断</span>
              <Badge tone="neutral">Developer</Badge>
            </summary>
            <div className="arena-dev-body">
              <ArenaSql />
              <DebugTrace />
            </div>
          </details>
        </div>
      </Tabs.Content>
      <Tabs.Content className="subtab-content" value="bench">
        <BenchCompare />
      </Tabs.Content>
      <Tabs.Content className="subtab-content" value="irf">
        <IrfCompare />
      </Tabs.Content>
    </Tabs.Root>
  </div>
}
