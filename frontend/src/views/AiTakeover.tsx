import { memo, useEffect, useRef, useState } from 'react'
import { Badge, Banner, Button, Panel } from '../components/ui'
import { stream } from '../lib/api'
import type { StreamEvent } from '../lib/api'
import { fmt, pct, signed } from '../lib/format'
import { errorMessage, runTakeover, useSession } from '../lib/store'
import type { AiArenaResult, TakeoverEvents, TakeoverMemo, TakeoverPilot, TakeoverPolicyChange, TakeoverResult, TakeoverUsage } from '../lib/types'
import { ArenaCharts } from './ArenaCharts'

interface AttemptActivity {
  number: number
  reasoning: string
  usage?: TakeoverUsage
  error?: string
}

interface TickActivity {
  tick: number
  worldTick?: number
  attempts: AttemptActivity[]
  tools: { tool: string; args: unknown }[]
  pilots: TakeoverPilot[]
  memos: TakeoverMemo[]
  changes?: TakeoverPolicyChange[]
}

type RunMode = 'takeover' | 'arena'
type ActivityEvent = Exclude<StreamEvent<TakeoverEvents>, { event: 'started' | 'result' }>
const defaultModel = 'deepseek-ai/DeepSeek-V4-Flash'
const formatValue = (value: unknown) => typeof value === 'number' ? fmt(value, 5) : JSON.stringify(value) ?? '—'
const pilotMetrics = [
  { key: 'mean_observed_gdp', label: '平均观测 GDP', level: fmt, delta: signed },
  { key: 'mean_observed_shortage', label: '平均短缺率', level: pct, delta: (value: number) => signed(value * 100, 2, ' pp') },
  { key: 'mean_observed_inflation', label: '平均月度通胀', level: pct, delta: (value: number) => signed(value * 100, 2, ' pp') },
] as const

function PilotCheck({ pilot }: { pilot: TakeoverPilot }) {
  return <details className="takeover-pilot" open>
    <summary>A/B 试点 · {pilot.sector_name_zh} · {pilot.horizon_ticks} 月</summary>
    <div className="table-scroll"><table className="data-table">
      <thead><tr><th scope="col">指标</th><th scope="col">对照</th><th scope="col">干预</th><th scope="col">变化</th></tr></thead>
      <tbody>{pilotMetrics.map(({ key, label, level, delta }) => <tr key={key}>
        <th scope="row">{label}</th><td>{level(pilot.control[key])}</td><td>{level(pilot.treatment[key])}</td><td>{delta(pilot.delta[key])}</td>
      </tr>)}</tbody>
    </table></div>
  </details>
}

const Activity = memo(function Activity({ activity }: { activity: TickActivity }) {
  const { attempts, tools, changes, pilots, memos } = activity
  const [showThinking, setShowThinking] = useState(true)
  return <article className="takeover-tick">
    <header>
      <h3>接管第 {activity.tick} 月 {activity.worldTick !== undefined && <span>· 世界 T{activity.worldTick}</span>}</h3>
      {changes && <Badge tone="positive">策略已执行</Badge>}
    </header>
    <button className="takeover-disclosure" type="button" aria-expanded={showThinking} onClick={() => setShowThinking(value => !value)}>模型推理</button>
    {attempts.length ? attempts.map(({ number, reasoning, usage, error }) => <section key={number} className="takeover-attempt">
      <header>
        <span>尝试 {number}</span>
        {usage && <Badge>缓存命中 {usage.cache_hit_rate === null ? '未报告' : pct(usage.cache_hit_rate, 1)}
          {usage.prompt_tokens !== null && ` · ${usage.cached_tokens ?? '—'}/${usage.prompt_tokens}`}
        </Badge>}
      </header>
      {error && <p className="arena-note">已丢弃并重试 · {error}</p>}
      {showThinking && <p className="takeover-thinking" tabIndex={reasoning ? 0 : undefined}>
        {reasoning || (usage || changes ? '此步没有返回可显示的推理。' : '等待模型输出…')}
      </p>}
    </section>) : showThinking && <p className="arena-note">等待模型输出…</p>}
    {tools.length > 0 && <details>
      <summary>工具调用 · {tools.map(({ tool }) => tool).join('、')}</summary>
      <pre tabIndex={0}>{JSON.stringify(tools, null, 2)}</pre>
    </details>}
    {pilots.map((pilot, index) => <PilotCheck key={`${pilot.attempt}-${index}`} pilot={pilot} />)}
    {memos.map((memo, index) => <section className="takeover-memo" key={`${memo.attempt}-${index}`}>
      <h4>战略备忘录</h4><p>{memo.note}</p>
    </section>)}
    {changes && <details open>
      <summary>24 维政策差异 · {changes.length} 项变化</summary>
      {changes.length ? <div className="table-scroll"><table className="data-table">
        <thead><tr><th scope="col">参数</th><th scope="col">执行前</th><th scope="col">执行后</th></tr></thead>
        <tbody>{changes.map(({ field, before, after }) => <tr key={field}><th scope="row">{field}</th><td>{formatValue(before)}</td><td>{formatValue(after)}</td></tr>)}</tbody>
      </table></div> : <p className="arena-note">模型保留了当前政策。</p>}
    </details>}
  </article>
})

function applyActivity(current: TickActivity[], event: ActivityEvent): TickActivity[] {
  const tick = event.data.tick
  const index = current.findIndex(step => step.tick === tick)
  const prior = current[index] ?? { tick, attempts: [], tools: [], pilots: [], memos: [] }
  const next = { ...prior }
  if (event.event === 'thinking' || event.event === 'usage' || event.event === 'retry') {
    const number = event.data.attempt ?? 1
    const found = prior.attempts.find(attempt => attempt.number === number)
    const attempt: AttemptActivity = found ? { ...found } : { number, reasoning: '' }
    if (event.event === 'thinking') attempt.reasoning += event.data.text
    if (event.event === 'usage') attempt.usage = event.data
    if (event.event === 'retry') attempt.error = event.data.error
    next.attempts = found ? prior.attempts.map(item => item === found ? attempt : item) : [...prior.attempts, attempt]
  }
  if (event.event === 'tool_call') next.tools = [...prior.tools, event.data]
  if (event.event === 'pilot') next.pilots = [...prior.pilots, event.data]
  if (event.event === 'memo') next.memos = [...prior.memos, event.data]
  if (event.event === 'policy') {
    next.changes = event.data.changes
    next.worldTick = event.data.world_tick ?? event.data.snapshot?.tick
  }
  return index < 0 ? [...current, next] : current.map((step, i) => i === index ? next : step)
}

export default function AiTakeover() {
  const busy = useSession(state => state.busy > 0)
  const ready = useSession(state => Boolean(state.snapshot?.latest_obs && state.snapshot.ledger.exact_conservation_ok))
  const [ticks, setTicks] = useState(5)
  const [model, setModel] = useState(defaultModel)
  const [mode, setMode] = useState<RunMode>('takeover')
  const [pending, setPending] = useState(false)
  const [steps, setSteps] = useState<TickActivity[]>([])
  const [report, setReport] = useState<TakeoverResult | AiArenaResult>()
  const [error, setError] = useState('')
  const controller = useRef<AbortController>(null)
  const buffered = useRef<ActivityEvent[]>([])
  const frame = useRef(0)

  useEffect(() => () => {
    controller.current?.abort()
    cancelAnimationFrame(frame.current)
  }, [])

  function flushActivity() {
    cancelAnimationFrame(frame.current)
    frame.current = 0
    const events = buffered.current.splice(0)
    if (events.length) setSteps(current => events.reduce(applyActivity, current))
  }

  function consume(event: StreamEvent<TakeoverEvents>) {
    if (event.event === 'started' || event.event === 'result') return
    buffered.current.push(event)
    if (!frame.current) frame.current = requestAnimationFrame(flushActivity)
  }

  async function start() {
    if (!ready || busy || controller.current || !Number.isInteger(ticks) || ticks < 1 || ticks > 24) return
    const request = new AbortController()
    controller.current = request
    setPending(true)
    setError('')
    setSteps([])
    setReport(undefined)
    try {
      const input = { ticks, model: model.trim() || undefined }
      const result = mode === 'arena'
        ? await stream('/api/ai/arena/stream', input, consume, request.signal)
        : await runTakeover(input, consume, request.signal)
      setReport(result)
    } catch (failure) {
      if (!request.signal.aborted) setError(errorMessage(failure))
    } finally {
      controller.current = null
      if (!request.signal.aborted) {
        flushActivity()
        setPending(false)
      }
    }
  }

  const benchmark = report && 'benchmark' in report ? report.benchmark as AiArenaResult['benchmark'] : undefined
  return <Panel className="arena-themed-panel" title="SiliconFlow 分配器" subtitle={mode === 'takeover'
    ? '模型每月根据当前观测选择政策，执行并推进主世界。'
    : 'AI、HiGHS OGAS 与 Market 由同一世界状态出发，在隔离分支中比较。'}>
    <div className="arena-stack">
      <div className="arena-controls arena-segment" role="group" aria-label="AI 运行方式">
        <Button disabled={pending} aria-pressed={mode === 'takeover'} onClick={() => setMode('takeover')}>实时接管</Button>
        <Button disabled={pending} aria-pressed={mode === 'arena'} onClick={() => setMode('arena')}>三方对照</Button>
      </div>
      <form className="takeover-form" onSubmit={event => { event.preventDefault(); void start() }}>
        <label className="arena-field">模型<input value={model} onChange={event => setModel(event.currentTarget.value)} disabled={pending} /></label>
        <label className="arena-field">推演月数<input type="number" min={1} max={24} required value={Number.isNaN(ticks) ? '' : ticks}
          onChange={event => setTicks(event.currentTarget.valueAsNumber)} disabled={pending} /></label>
        <Button variant="primary" type="submit" disabled={!ready || busy || pending}>{pending ? '推演中…' : mode === 'arena' ? '运行 AI 三方对照' : '启动实时接管'}</Button>
      </form>
      {pending && <p role="status" className="arena-note">等待下一步政策 · 已执行 {steps.filter(step => step.changes).length} / {ticks} 月</p>}
      {error && <Banner>{error}</Banner>}
      {report && <div className="takeover-summary" role="status">
        <Badge tone="positive">{report.completed_ticks} / {report.ticks} 月</Badge>
        <Badge>{report.valid_actions} 次有效政策{report.attempts !== undefined && ` / ${report.attempts} 次请求`}</Badge>
        <Badge>缓存命中 {report.cache_hit_rate === null ? '未报告' : pct(report.cache_hit_rate, 1)}</Badge>
        <span>{report.cached_tokens ?? '—'} / {report.prompt_tokens ?? '—'} 提示词元</span>
      </div>}
      {benchmark && <section className="arena-stack" aria-label="AI 三方对照结果">
        <p className="arena-note">HiGHS 求解 {benchmark.ogas_highs_ticks} / {benchmark.ogas.ticks} 月 · 约束放宽 {benchmark.ogas_relaxed_ticks} 月</p>
        <ArenaCharts result={benchmark} />
      </section>}
      {steps.length > 0 && <section className="takeover-journal" aria-label="实时模型活动" tabIndex={0}>
        {steps.map(activity => <Activity key={activity.tick} activity={activity} />)}
      </section>}
    </div>
  </Panel>
}
