import { AlertTriangle, Brain, ChevronDown, ChevronUp, FileText, RefreshCw, RotateCcw, SlidersHorizontal, Square, Wrench } from 'lucide-react'
import { memo, useEffect, useId, useRef, useState } from 'react'
import { Badge, Banner, Button, Panel, Switch } from '../components/ui'
import { getAiProvider, stream } from '../lib/api'
import type { StreamEvent } from '../lib/api'
import { fmt, pct, signed } from '../lib/format'
import { errorMessage, runTakeover, useSession } from '../lib/store'
import type {
  AiArenaResult,
  AiProviderStatus,
  ArenaCompetitorKind,
  ArenaCompetitorSpec,
  ExogenousShock,
  McpTakeoverOptions,
  TakeoverEvents,
  TakeoverMemo,
  TakeoverPilot,
  TakeoverPolicyChange,
  TakeoverResult,
  TakeoverUsage,
} from '../lib/types'
import { ArenaCharts } from './ArenaCharts'

interface AttemptActivity {
  number: number
  reasoning: string
  usage?: TakeoverUsage
  error?: string
}

interface TickActivity {
  key: string
  tick: number
  competitorIndex?: number
  competitorLabel?: string
  worldTick?: number
  calledModel?: boolean
  attempts: AttemptActivity[]
  tools: { tool: string; args: unknown }[]
  pilots: TakeoverPilot[]
  memos: TakeoverMemo[]
  changes?: TakeoverPolicyChange[]
}

interface McpAdvancedSettings {
  callInterval: number
  temperature: number
  maxTokens: number
  maxRetries: number
  allowPilot: boolean
  allowMemo: boolean
}

const DEFAULT_MCP_SETTINGS: McpAdvancedSettings = {
  callInterval: 1,
  temperature: 0.2,
  maxTokens: 8192,
  maxRetries: 3,
  allowPilot: true,
  allowMemo: true,
}

const DEFAULT_COMPETITORS: [ArenaCompetitorSpec, ArenaCompetitorSpec, ArenaCompetitorSpec] = [
  { kind: 'llm' },
  { kind: 'ogas' },
  { kind: 'market' },
]

const MCP_SETTINGS_KEY = 'sociosim-mcp-advanced-v1'
const ARENA_COMPETITORS_KEY = 'sociosim-arena-competitors-v1'
const INTERVAL_PRESETS = [1, 3, 6, 12] as const
const TOKEN_PRESETS = [4096, 8192, 16384] as const
const SLOT_TITLES = ['参赛方 A', '参赛方 B', '参赛方 C'] as const

function loadMcpSettings(): McpAdvancedSettings {
  try {
    const raw = localStorage.getItem(MCP_SETTINGS_KEY)
    if (!raw) return DEFAULT_MCP_SETTINGS
    const parsed = JSON.parse(raw) as Partial<McpAdvancedSettings>
    return {
      callInterval: Number.isInteger(parsed.callInterval) && parsed.callInterval! >= 1 && parsed.callInterval! <= 12
        ? parsed.callInterval! : DEFAULT_MCP_SETTINGS.callInterval,
      temperature: typeof parsed.temperature === 'number' && Number.isFinite(parsed.temperature)
        ? Math.min(2, Math.max(0, Number(parsed.temperature.toFixed(2)))) : DEFAULT_MCP_SETTINGS.temperature,
      maxTokens: Number.isInteger(parsed.maxTokens) && parsed.maxTokens! >= 1024 && parsed.maxTokens! <= 32768
        ? parsed.maxTokens! : DEFAULT_MCP_SETTINGS.maxTokens,
      maxRetries: Number.isInteger(parsed.maxRetries) && parsed.maxRetries! >= 1 && parsed.maxRetries! <= 5
        ? parsed.maxRetries! : DEFAULT_MCP_SETTINGS.maxRetries,
      allowPilot: typeof parsed.allowPilot === 'boolean' ? parsed.allowPilot : DEFAULT_MCP_SETTINGS.allowPilot,
      allowMemo: typeof parsed.allowMemo === 'boolean' ? parsed.allowMemo : DEFAULT_MCP_SETTINGS.allowMemo,
    }
  } catch {
    return DEFAULT_MCP_SETTINGS
  }
}

function isValidCompetitor(item: unknown): item is ArenaCompetitorSpec {
  if (!item || typeof item !== 'object' || !('kind' in item)) return false
  const kind = (item as { kind: unknown }).kind
  return kind === 'llm' || kind === 'ogas' || kind === 'market' || kind === 'angang'
}

function loadCompetitors(): [ArenaCompetitorSpec, ArenaCompetitorSpec, ArenaCompetitorSpec] {
  try {
    const raw = localStorage.getItem(ARENA_COMPETITORS_KEY)
    if (!raw) return DEFAULT_COMPETITORS
    const parsed = JSON.parse(raw) as unknown
    if (Array.isArray(parsed) && parsed.length === 3 && parsed.every(isValidCompetitor)) {
      return [parsed[0], parsed[1], parsed[2]]
    }
    return DEFAULT_COMPETITORS
  } catch {
    return DEFAULT_COMPETITORS
  }
}

type RunMode = 'takeover' | 'arena'
type ActivityEvent = Exclude<StreamEvent<TakeoverEvents>, { event: 'started' | 'result' }>
const formatValue = (value: unknown) => typeof value === 'number' ? fmt(value, 5) : JSON.stringify(value) ?? '—'
const pilotMetrics = [
  { key: 'mean_observed_gdp', label: '平均观测 GDP', level: fmt, delta: signed },
  { key: 'mean_observed_unemployment', label: '平均失业率', level: pct, delta: (value: number) => signed(value * 100, 2, ' pp') },
  { key: 'mean_observed_shortage', label: '平均短缺率', level: pct, delta: (value: number) => signed(value * 100, 2, ' pp') },
  { key: 'mean_observed_inflation', label: '平均月度通胀', level: pct, delta: (value: number) => signed(value * 100, 2, ' pp') },
  { key: 'mean_observed_stability', label: '平均社会稳定', level: pct, delta: (value: number) => signed(value * 100, 2, ' pp') },
  { key: 'mean_observed_ecology', label: '平均生态健康', level: pct, delta: (value: number) => signed(value * 100, 2, ' pp') },
] as const

function PilotCheck({ pilot }: { pilot: TakeoverPilot }) {
  const rows = pilotMetrics.filter(({ key }) => typeof pilot.control[key] === 'number' && typeof pilot.treatment[key] === 'number')
  return <details className="takeover-pilot" open>
    <summary>A/B 试点 · {pilot.sector_name_zh} · {pilot.horizon_ticks} 月</summary>
    <div className="table-scroll"><table className="data-table">
      <thead><tr><th scope="col">指标</th><th scope="col">对照</th><th scope="col">干预</th><th scope="col">变化</th></tr></thead>
      <tbody>{rows.map(({ key, label, level, delta }) => <tr key={key}>
        <th scope="row">{label}</th>
        <td>{level(pilot.control[key] as number)}</td>
        <td>{level(pilot.treatment[key] as number)}</td>
        <td>{delta(pilot.delta[key] as number)}</td>
      </tr>)}</tbody>
    </table></div>
  </details>
}

function formatDelta(before: unknown, after: unknown): { text: string; tone: 'up' | 'down' } | null {
  if (typeof before !== 'number' || typeof after !== 'number') return null
  const delta = after - before
  if (!Number.isFinite(delta) || Math.abs(delta) < 1e-7) return null
  return {
    text: `${delta > 0 ? '+' : ''}${fmt(delta, 4)}`,
    tone: delta > 0 ? 'up' : 'down',
  }
}

const Activity = memo(function Activity({
  activity,
  defaultExpanded,
  expandSignal,
  isLast,
}: {
  activity: TickActivity
  defaultExpanded: boolean
  expandSignal?: { version: number; open: boolean }
  isLast?: boolean
}) {
  const { attempts, tools, changes, pilots, memos, calledModel, competitorLabel } = activity
  const [expanded, setExpanded] = useState(defaultExpanded)
  const [showThinking, setShowThinking] = useState(false)
  const intervalHold = calledModel === false
  const hasError = attempts.some(item => Boolean(item.error))
  const lastUsage = [...attempts].reverse().find(item => item.usage)?.usage
  const nodeState = intervalHold
    ? 'hold'
    : !changes
      ? 'pending'
      : changes.length > 0
        ? 'changed'
        : 'unchanged'
  const totalReasoningChars = attempts.reduce((sum, item) => sum + item.reasoning.length, 0)

  useEffect(() => {
    if (defaultExpanded) setExpanded(true)
  }, [defaultExpanded])

  useEffect(() => {
    if (expandSignal) setExpanded(expandSignal.open)
  }, [expandSignal])

  return (
    <div
      className="timeline-item"
      data-state={nodeState}
      data-error={hasError ? 'true' : undefined}
      data-last={isLast ? 'true' : undefined}
    >
      <div className="timeline-rail" aria-hidden>
        <span className="timeline-node">
          {nodeState === 'pending' && <span className="timeline-node-pulse" />}
        </span>
      </div>
      <article
        className="takeover-tick-card"
        data-open={expanded ? 'true' : undefined}
        data-state={nodeState}
        data-error={hasError ? 'true' : undefined}
      >
        <button
          type="button"
          className="takeover-tick-summary"
          aria-expanded={expanded}
          onClick={() => setExpanded(open => !open)}
        >
          <span className="takeover-tick-title">
            <span className="timeline-chevron">
              {expanded ? <ChevronUp size={14} aria-hidden /> : <ChevronDown size={14} aria-hidden />}
            </span>
            <span className="timeline-month-tag">M{String(activity.tick).padStart(2, '0')}</span>
            {competitorLabel && <Badge tone="accent">{competitorLabel}</Badge>}
            <strong className="timeline-tick-label">接管第 {activity.tick} 月</strong>
            {activity.worldTick !== undefined && <span className="timeline-world-tick">T{activity.worldTick}</span>}
          </span>
          <span className="takeover-tick-badges">
            {intervalHold ? (
              <Badge tone="neutral">沿用上期政策</Badge>
            ) : changes ? (
              <Badge tone={changes.length > 0 ? 'positive' : 'neutral'}>
                {changes.length ? `${changes.length} 项改动` : '维持不变'}
              </Badge>
            ) : (
              <Badge tone="accent">决策中…</Badge>
            )}
            {hasError && <Badge tone="negative">含重试</Badge>}
            {lastUsage && (
              <Badge>
                缓存 {lastUsage.cache_hit_rate === null ? '—' : pct(lastUsage.cache_hit_rate, 1)}
              </Badge>
            )}
          </span>
        </button>

        {expanded && (
          <div className="takeover-tick-body">
            {!intervalHold && <>
              <div className="timeline-detail-bar">
                <button
                  className="takeover-disclosure"
                  type="button"
                  aria-expanded={showThinking}
                  data-active={showThinking ? 'true' : undefined}
                  onClick={() => setShowThinking(value => !value)}
                >
                  <Brain size={13} aria-hidden />
                  <span>{showThinking ? '收起模型推理' : '展开模型推理'}</span>
                  {totalReasoningChars > 0 && (
                    <span className="timeline-meta-count">{totalReasoningChars} 字</span>
                  )}
                </button>
                {attempts.length > 1 && (
                  <span className="timeline-meta-count">{attempts.length} 次尝试</span>
                )}
              </div>
              {attempts.length ? attempts.map(({ number, reasoning, usage, error }) => (
                <section key={number} className="takeover-attempt" data-error={error ? 'true' : undefined}>
                  <header>
                    <span className="timeline-attempt-label">尝试 #{number}</span>
                    {usage && (
                      <Badge>
                        缓存命中 {usage.cache_hit_rate === null ? '未报告' : pct(usage.cache_hit_rate, 1)}
                        {usage.prompt_tokens !== null && ` · ${usage.cached_tokens ?? '—'}/${usage.prompt_tokens}`}
                      </Badge>
                    )}
                  </header>
                  {error && (
                    <div className="timeline-attempt-error" role="status">
                      <AlertTriangle size={13} aria-hidden />
                      <span>已丢弃并重试 · {error}</span>
                    </div>
                  )}
                  {showThinking && (
                    <p className="takeover-thinking" tabIndex={0}>
                      {reasoning || (usage || changes ? '此步没有返回可显示的推理。' : '等待模型输出…')}
                    </p>
                  )}
                </section>
              )) : showThinking && <p className="arena-note">等待模型输出…</p>}
            </>}
            {tools.length > 0 && (
              <details className="timeline-subdetails">
                <summary>
                  <Wrench size={13} aria-hidden />
                  <span>工具调用 · {tools.map(({ tool }) => tool).join('、')}</span>
                </summary>
                <pre tabIndex={0}>{JSON.stringify(tools, null, 2)}</pre>
              </details>
            )}
            {pilots.map((pilot, index) => <PilotCheck key={`${pilot.attempt}-${index}`} pilot={pilot} />)}
            {memos.map((memo, index) => (
              <section className="takeover-memo" key={`${memo.attempt}-${index}`}>
                <h4><FileText size={13} aria-hidden /> 战略备忘录</h4>
                <p>{memo.note}</p>
              </section>
            ))}
            {changes && !intervalHold && (
              <details className="timeline-subdetails" open={changes.length > 0}>
                <summary>政策差异 · {changes.length} 项变化</summary>
                {changes.length ? (
                  <div className="table-scroll">
                    <table className="data-table timeline-diff-table">
                      <thead>
                        <tr>
                          <th scope="col">参数</th>
                          <th scope="col">执行前</th>
                          <th scope="col">执行后</th>
                          <th scope="col">净变化</th>
                        </tr>
                      </thead>
                      <tbody>
                        {changes.map(({ field, before, after }) => {
                          const delta = formatDelta(before, after)
                          return (
                            <tr key={field}>
                              <th scope="row" className="timeline-diff-field">{field}</th>
                              <td className="timeline-diff-before">{formatValue(before)}</td>
                              <td className="timeline-diff-after">{formatValue(after)}</td>
                              <td className="timeline-diff-delta" data-tone={delta?.tone}>
                                {delta ? delta.text : '—'}
                              </td>
                            </tr>
                          )
                        })}
                      </tbody>
                    </table>
                  </div>
                ) : (
                  <p className="arena-note">模型保留了当前政策。</p>
                )}
              </details>
            )}
          </div>
        )}
      </article>
    </div>
  )
})

function applyActivity(current: TickActivity[], event: ActivityEvent): TickActivity[] {
  const tick = event.data.tick
  const competitorIndex = event.data.competitor_index
  const key = `${competitorIndex ?? 0}-${tick}`
  const index = current.findIndex(step => step.key === key)
  const prior = current[index] ?? {
    key,
    tick,
    competitorIndex,
    competitorLabel: event.data.competitor_label,
    attempts: [],
    tools: [],
    pilots: [],
    memos: [],
  }
  const next: TickActivity = {
    ...prior,
    competitorLabel: event.data.competitor_label ?? prior.competitorLabel,
  }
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
    next.calledModel = event.data.called_model
    next.worldTick = event.data.world_tick ?? event.data.snapshot?.tick
  }
  return index < 0 ? [...current, next] : current.map((step, i) => i === index ? next : step)
}

export default function AiTakeover({
  configuredModel,
  embedded = false,
  controlledMode,
}: {
  configuredModel?: string
  embedded?: boolean
  controlledMode?: RunMode
}) {
  const busy = useSession(state => state.busy > 0)
  const ready = useSession(state => Boolean(state.snapshot?.latest_obs && state.snapshot.ledger.exact_conservation_ok))
  const shockOptions = useSession(state => state.snapshot?.shock_options ?? [])
  const [ticks, setTicks] = useState(5)
  const [shock, setShock] = useState<ExogenousShock | ''>('')
  const [localMode, setLocalMode] = useState<RunMode>(controlledMode ?? 'takeover')
  const mode = controlledMode ?? localMode
  const [advancedOpen, setAdvancedOpen] = useState(false)
  const [settings, setSettings] = useState<McpAdvancedSettings>(loadMcpSettings)
  const [competitors, setCompetitors] = useState<[ArenaCompetitorSpec, ArenaCompetitorSpec, ArenaCompetitorSpec]>(loadCompetitors)
  const [providerStatus, setProviderStatus] = useState<AiProviderStatus>()
  const [pending, setPending] = useState(false)
  const [steps, setSteps] = useState<TickActivity[]>([])
  const [report, setReport] = useState<TakeoverResult | AiArenaResult>()
  const [error, setError] = useState('')
  const [lastRequestedTicks, setLastRequestedTicks] = useState<number>()
  const [expandSignal, setExpandSignal] = useState<{ version: number; open: boolean }>()
  const controller = useRef<AbortController>(null)
  const buffered = useRef<ActivityEvent[]>([])
  const frame = useRef(0)
  const listBaseId = useId()

  useEffect(() => {
    let active = true
    const load = () => {
      void getAiProvider().then(res => { if (active) setProviderStatus(res) }).catch(() => undefined)
    }
    load()
    window.addEventListener('sociosim:providers-changed', load)
    return () => {
      active = false
      window.removeEventListener('sociosim:providers-changed', load)
    }
  }, [])

  useEffect(() => {
    try { localStorage.setItem(MCP_SETTINGS_KEY, JSON.stringify(settings)) } catch { /* ignore */ }
  }, [settings])

  useEffect(() => {
    try { localStorage.setItem(ARENA_COMPETITORS_KEY, JSON.stringify(competitors)) } catch { /* ignore */ }
  }, [competitors])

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

  function updateSetting<K extends keyof McpAdvancedSettings>(key: K, value: McpAdvancedSettings[K]) {
    setSettings(current => ({ ...current, [key]: value }))
  }

  function updateCompetitorKind(index: number, kind: ArenaCompetitorKind) {
    setCompetitors(current => {
      const next = [...current] as [ArenaCompetitorSpec, ArenaCompetitorSpec, ArenaCompetitorSpec]
      const prevLabel = current[index].label
      next[index] = kind === 'llm'
        ? { kind: 'llm', label: prevLabel }
        : { kind, label: prevLabel }
      return next
    })
  }

  function updateCompetitor(index: number, patch: Partial<ArenaCompetitorSpec>) {
    setCompetitors(current => {
      const next = [...current] as [ArenaCompetitorSpec, ArenaCompetitorSpec, ArenaCompetitorSpec]
      next[index] = { ...next[index], ...patch } as ArenaCompetitorSpec
      return next
    })
  }

  const profiles = providerStatus?.profiles ?? []
  const activeProfile = profiles.find(item => item.id === providerStatus?.active_id)
  const llmSlotCount = mode === 'arena' ? competitors.filter(item => item.kind === 'llm').length : 1

  function slotLlmReady(spec: ArenaCompetitorSpec): boolean {
    if (spec.kind !== 'llm') return true
    const profile = spec.provider_id
      ? profiles.find(item => item.id === spec.provider_id)
      : activeProfile
    if (profile) {
      return Boolean(profile.base_url && (spec.model?.trim() || profile.model))
    }
    return Boolean(configuredModel)
  }

  const canStart = mode === 'arena'
    ? competitors.every(slotLlmReady)
    : Boolean(configuredModel)

  async function start(overrideTicks?: number) {
    const runTicks = overrideTicks ?? ticks
    if (!canStart || !ready || busy || controller.current || !Number.isInteger(runTicks) || runTicks < 1 || runTicks > 60) return
    const request = new AbortController()
    controller.current = request
    setPending(true)
    setError('')
    setSteps([])
    setReport(undefined)
    setExpandSignal(undefined)
    setLastRequestedTicks(runTicks)
    try {
      const input: McpTakeoverOptions = {
        ticks: runTicks,
        call_interval: Math.min(12, Math.max(1, Math.round(settings.callInterval || 1))),
        temperature: Math.min(2, Math.max(0, Number(settings.temperature.toFixed(2)))),
        max_tokens: Math.min(32768, Math.max(1024, Math.round(settings.maxTokens || 8192))),
        max_retries: Math.min(5, Math.max(1, Math.round(settings.maxRetries || 3))),
        allow_pilot: settings.allowPilot,
        allow_memo: settings.allowMemo,
        ...(mode === 'arena' ? { competitors, ...(shock ? { shock } : {}) } : {}),
      }
      const result = mode === 'arena'
        ? await stream('/api/ai/arena/stream', input, consume, request.signal)
        : await runTakeover(input, consume, request.signal)
      setReport(result)
    } catch (failure) {
      if (request.signal.aborted) {
        setError('已手动停止推演，可点击下方按钮手动重试。')
      } else {
        setError(errorMessage(failure))
      }
    } finally {
      controller.current = null
      flushActivity()
      setPending(false)
    }
  }

  function stop() {
    controller.current?.abort()
  }

  const completedSteps = steps.filter(step => Boolean(step.changes)).length
  const remainingTakeoverTicks = mode === 'takeover' && lastRequestedTicks
    ? Math.max(0, lastRequestedTicks - completedSteps)
    : 0

  const benchmark = report && 'benchmark' in report ? report.benchmark as AiArenaResult['benchmark'] : undefined
  const hasOgasInBenchmark = benchmark?.competitors
    ? benchmark.competitors.some(item => item.kind === 'ogas')
    : Boolean(benchmark)
  const isCustom = settings.callInterval !== DEFAULT_MCP_SETTINGS.callInterval
    || Math.abs(settings.temperature - DEFAULT_MCP_SETTINGS.temperature) > 1e-6
    || settings.maxTokens !== DEFAULT_MCP_SETTINGS.maxTokens
    || settings.maxRetries !== DEFAULT_MCP_SETTINGS.maxRetries
    || !settings.allowPilot || !settings.allowMemo
  const summaryText = `1次/${settings.callInterval}月 · T=${settings.temperature.toFixed(2)} · ${settings.maxTokens} tok`
  const expectedLlmSteps = ticks * Math.max(1, llmSlotCount)

  const body = (
    <div className="arena-stack">
      {!controlledMode && (
        <div className="arena-controls arena-segment" role="group" aria-label="AI 运行方式">
          <Button disabled={pending} aria-pressed={mode === 'takeover'} onClick={() => setLocalMode('takeover')}>实时接管</Button>
          <Button disabled={pending} aria-pressed={mode === 'arena'} onClick={() => setLocalMode('arena')}>三方对照</Button>
        </div>
      )}
      {mode === 'arena' && <section className="arena-competitors-box" aria-label="自定义三方对照参赛方">
        <div className="arena-competitors-head">
          <strong>自定义三方参赛组合</strong>
          <div className="arena-controls">
            <Button type="button" variant="ghost" disabled={pending} onClick={() => setCompetitors(DEFAULT_COMPETITORS)}>
              默认：LLM vs OGAS vs Market
            </Button>
            <Button type="button" variant="ghost" disabled={pending} onClick={() => {
              const p1 = profiles[0]?.id
              const p2 = profiles[1]?.id ?? p1
              setCompetitors([
                { kind: 'llm', provider_id: p1, model: profiles[0]?.model || undefined },
                { kind: 'llm', provider_id: p2, model: profiles[1]?.models[1] || profiles[1]?.model || undefined },
                { kind: 'market' },
              ])
            }}>
              双 LLM vs Market
            </Button>
            <Button type="button" variant="ghost" disabled={pending} onClick={() => {
              setCompetitors([
                { kind: 'llm', provider_id: profiles[0]?.id, model: profiles[0]?.model || undefined },
                { kind: 'llm', provider_id: profiles[1]?.id ?? profiles[0]?.id, model: profiles[1]?.model || profiles[0]?.models[1] || undefined },
                { kind: 'llm', provider_id: profiles[2]?.id ?? profiles[0]?.id, model: profiles[2]?.model || profiles[0]?.models[2] || undefined },
              ])
            }}>
              三 LLM 对比
            </Button>
          </div>
        </div>
        <div className="arena-competitors-grid">
          {competitors.map((spec, idx) => {
            const listId = `${listBaseId}-slot-${idx}`
            const selectedProfile = spec.kind === 'llm'
              ? (spec.provider_id ? profiles.find(item => item.id === spec.provider_id) : activeProfile)
              : undefined
            const modelChoices = selectedProfile?.models ?? []
            return (
              <div key={idx} className="arena-competitor-slot">
                <span className="arena-competitor-title">{SLOT_TITLES[idx]}</span>
                <label className="arena-field">策略类型
                  <select value={spec.kind} disabled={pending}
                    onChange={event => updateCompetitorKind(idx, event.currentTarget.value as ArenaCompetitorKind)}>
                    <option value="llm">LLM 模型</option>
                    <option value="ogas">HiGHS OGAS</option>
                    <option value="market">Market 基准</option>
                    <option value="angang">社会民主</option>
                  </select>
                </label>
                {spec.kind === 'llm' && <>
                  <label className="arena-field">API 接口
                    <select value={spec.provider_id ?? ''} disabled={pending}
                      onChange={event => {
                        const nextId = event.currentTarget.value || undefined
                        const nextProfile = nextId ? profiles.find(item => item.id === nextId) : activeProfile
                        updateCompetitor(idx, { provider_id: nextId, model: nextProfile?.model || '' })
                      }}>
                      <option value="">
                        跟随当前激活接口{activeProfile ? `（${activeProfile.name}）` : ''}
                      </option>
                      {profiles.map(item => (
                        <option key={item.id} value={item.id}>{item.name}</option>
                      ))}
                    </select>
                  </label>
                  <label className="arena-field">模型 ID
                    <input list={modelChoices.length > 0 ? listId : undefined}
                      value={spec.model ?? ''} disabled={pending}
                      placeholder={selectedProfile?.model ? `默认：${selectedProfile.model}` : '输入或选择模型 ID'}
                      onChange={event => updateCompetitor(idx, { model: event.currentTarget.value })} />
                    {modelChoices.length > 0 && <datalist id={listId}>
                      {modelChoices.map(id => <option key={id} value={id} />)}
                    </datalist>}
                  </label>
                </>}
                <label className="arena-field">图例名称（可选）
                  <input value={spec.label ?? ''} disabled={pending}
                    placeholder={spec.kind === 'llm' ? '默认显示模型名' : '默认策略名称'}
                    onChange={event => updateCompetitor(idx, { label: event.currentTarget.value })} />
                </label>
              </div>
            )
          })}
        </div>
      </section>}
      <form className="takeover-form" onSubmit={event => { event.preventDefault(); void start() }}>
        <p className="arena-note">
          {mode === 'arena'
            ? (canStart ? `共 ${llmSlotCount} 个 LLM 参赛位准备就绪` : '请为选中的 LLM 参赛位配置 API 接口与模型。')
            : (configuredModel ? `使用模型 ${configuredModel}` : '请先配置 AI 提供方。')}
        </p>
        <label className="arena-field">推演月数<input type="number" min={1} max={60} required value={Number.isNaN(ticks) ? '' : ticks}
          onChange={event => setTicks(event.currentTarget.valueAsNumber)} disabled={pending} /></label>
        {mode === 'arena' && shockOptions.length > 0 && (
          <label className="arena-field">压力测试剧本
            <select value={shock} disabled={pending} onChange={event => setShock(event.currentTarget.value as ExogenousShock | '')}>
              <option value="">跟随当前世界状态</option>
              {shockOptions.map(item => <option key={item.id} value={item.id}>{item.label_zh}</option>)}
            </select>
          </label>
        )}
        <div className="arena-controls">
          <Button variant="primary" type="submit" disabled={!canStart || !ready || busy || pending}>
            {pending ? '推演中…' : mode === 'arena' ? '运行三方对照' : '启动实时接管'}
          </Button>
          {pending && (
            <Button type="button" onClick={stop}>
              <Square size={13} aria-hidden /> 停止
            </Button>
          )}
        </div>
      </form>
      <div className="mcp-submenu-bar">
        <Button
          type="button"
          variant="ghost"
          aria-expanded={advancedOpen}
          aria-controls="mcp-advanced-submenu"
          onClick={() => setAdvancedOpen(open => !open)}
        >
          <SlidersHorizontal size={14} aria-hidden />
          MCP 高级设置
          {advancedOpen ? <ChevronUp size={14} aria-hidden /> : <ChevronDown size={14} aria-hidden />}
        </Button>
        <Badge tone={isCustom ? 'accent' : 'neutral'}>{summaryText}</Badge>
        {!settings.allowPilot && <Badge>已关闭试点</Badge>}
        {!settings.allowMemo && <Badge>已关闭备忘录</Badge>}
      </div>
      {advancedOpen && <section id="mcp-advanced-submenu" className="mcp-submenu" aria-label="MCP 高级设置二级菜单">
        <div className="mcp-submenu-grid">
          <div className="mcp-setting-block">
            <div className="mcp-setting-head">
              <label htmlFor="mcp-call-interval">调用间隔 (1次 / N tick)</label>
              <span className="mcp-setting-value">每 {settings.callInterval} 月调用一次</span>
            </div>
            <div className="arena-controls arena-segment" role="group" aria-label="调用间隔预设">
              {INTERVAL_PRESETS.map(preset => (
                <Button key={preset} type="button" disabled={pending} aria-pressed={settings.callInterval === preset}
                  onClick={() => updateSetting('callInterval', preset)}>
                  1次/{preset}tick
                </Button>
              ))}
              <input id="mcp-call-interval" className="mcp-inline-num" type="number" min={1} max={12} disabled={pending}
                value={settings.callInterval}
                onChange={event => {
                  const v = event.currentTarget.valueAsNumber
                  if (Number.isFinite(v)) updateSetting('callInterval', Math.min(12, Math.max(1, Math.round(v))))
                }} />
            </div>
            <p className="arena-note">间隔期内自动沿用最近一次决策的政策，减少高频 API 调用并观察政策滞后效应。</p>
          </div>

          <div className="mcp-setting-block">
            <div className="mcp-setting-head">
              <label htmlFor="mcp-temperature">采样温度 (Temperature)</label>
              <span className="mcp-setting-value">{settings.temperature.toFixed(2)}</span>
            </div>
            <input id="mcp-temperature" type="range" min={0} max={1.5} step={0.05} disabled={pending}
              value={settings.temperature}
              onChange={event => updateSetting('temperature', Number(event.currentTarget.value))} />
            <p className="arena-note">较低温度（0.0–0.3）输出更稳定确定；较高温度可增加政策探索多样性。</p>
          </div>

          <div className="mcp-setting-block">
            <div className="mcp-setting-head">
              <label htmlFor="mcp-max-tokens">最大输出令牌 (max_tokens)</label>
              <span className="mcp-setting-value">{settings.maxTokens}</span>
            </div>
            <div className="arena-controls arena-segment" role="group" aria-label="最大输出令牌预设">
              {TOKEN_PRESETS.map(preset => (
                <Button key={preset} type="button" disabled={pending} aria-pressed={settings.maxTokens === preset}
                  onClick={() => updateSetting('maxTokens', preset)}>
                  {preset}
                </Button>
              ))}
              <input id="mcp-max-tokens" className="mcp-inline-num" type="number" min={1024} max={32768} step={512} disabled={pending}
                value={settings.maxTokens}
                onChange={event => {
                  const v = event.currentTarget.valueAsNumber
                  if (Number.isFinite(v)) updateSetting('maxTokens', Math.min(32768, Math.max(1024, Math.round(v))))
                }} />
            </div>
            <p className="arena-note">思考链较长的推理模型建议设为 8192 或 16384，避免工具调用前被截断。</p>
          </div>

          <div className="mcp-setting-block">
            <div className="mcp-setting-head">
              <label htmlFor="mcp-max-retries">单期异常重试次数与可选工具</label>
              <span className="mcp-setting-value">最多 {settings.maxRetries} 次</span>
            </div>
            <div className="mcp-tools-row">
              <label className="mcp-retry-field">重试上限
                <input id="mcp-max-retries" className="mcp-inline-num" type="number" min={1} max={5} disabled={pending}
                  value={settings.maxRetries}
                  onChange={event => {
                    const v = event.currentTarget.valueAsNumber
                    if (Number.isFinite(v)) updateSetting('maxRetries', Math.min(5, Math.max(1, Math.round(v))))
                  }} />
              </label>
              <div className="mcp-switch-item">
                <Switch id="mcp-allow-pilot" checked={settings.allowPilot} disabled={pending}
                  onCheckedChange={checked => updateSetting('allowPilot', checked)} />
                <label htmlFor="mcp-allow-pilot">A/B 试点工具</label>
              </div>
              <div className="mcp-switch-item">
                <Switch id="mcp-allow-memo" checked={settings.allowMemo} disabled={pending}
                  onCheckedChange={checked => updateSetting('allowMemo', checked)} />
                <label htmlFor="mcp-allow-memo">战略备忘录</label>
              </div>
            </div>
          </div>
        </div>
        <div className="arena-controls">
          <Button type="button" variant="ghost" disabled={pending || !isCustom} onClick={() => setSettings(DEFAULT_MCP_SETTINGS)}>
            <RotateCcw size={13} aria-hidden /> 恢复默认设置
          </Button>
        </div>
      </section>}
      {pending && <p role="status" className="arena-note">
        {llmSlotCount > 0 ? `推演中 · 已完成 ${steps.filter(step => step.changes).length} / ${expectedLlmSteps} 步` : '正在运行算法三方对照…'}
      </p>}
      {error && (
        <div className="takeover-error-box">
          <Banner>{error}</Banner>
          <div className="arena-controls">
            {mode === 'takeover' && remainingTakeoverTicks > 0 && remainingTakeoverTicks < (lastRequestedTicks ?? 0) ? (
              <>
                <Button variant="primary" type="button" disabled={!canStart || !ready || busy || pending} onClick={() => void start(remainingTakeoverTicks)}>
                  <RefreshCw size={13} aria-hidden /> 从失败处续跑剩余 {remainingTakeoverTicks} 月
                </Button>
                <Button type="button" disabled={!canStart || !ready || busy || pending} onClick={() => void start(lastRequestedTicks)}>
                  重新运行全部 {lastRequestedTicks} 月
                </Button>
              </>
            ) : (
              <Button variant="primary" type="button" disabled={!canStart || !ready || busy || pending} onClick={() => void start(lastRequestedTicks)}>
                <RefreshCw size={13} aria-hidden /> 手动重试
              </Button>
            )}
          </div>
        </div>
      )}
      {report && <div className="takeover-summary" role="status">
        <Badge tone="positive">{report.completed_ticks} / {report.ticks} 月</Badge>
        <Badge>{report.valid_actions} 次模型决策{report.call_interval && report.call_interval > 1 ? `（每 ${report.call_interval} 月）` : ''}{report.attempts !== undefined && ` / ${report.attempts} 次请求`}</Badge>
        <Badge>缓存命中 {report.cache_hit_rate === null ? '未报告' : pct(report.cache_hit_rate, 1)}</Badge>
        <span>{report.cached_tokens ?? '—'} / {report.prompt_tokens ?? '—'} 提示词元</span>
      </div>}
      {benchmark && <section className="arena-stack" aria-label="AI 三方对照结果">
        {hasOgasInBenchmark && <p className="arena-note">HiGHS 求解 {benchmark.ogas_highs_ticks} / {ticks} 月 · 约束放宽 {benchmark.ogas_relaxed_ticks} 月</p>}
        <ArenaCharts result={benchmark} />
      </section>}
      {steps.length > 0 && (
        <section className="takeover-journal" aria-label="实时模型活动">
          <div className="takeover-journal-head">
            <div className="timeline-head-title">
              <strong>推演时间线</strong>
              <div className="timeline-head-stats">
                <span className="timeline-stat-pill">{steps.length} 节点</span>
                <span className="timeline-stat-pill" data-tone="positive">已执行 {completedSteps} 期</span>
              </div>
            </div>
            <div className="arena-controls">
              <Button type="button" variant="ghost" onClick={() => setExpandSignal(prev => ({ version: (prev?.version ?? 0) + 1, open: true }))}>全部展开</Button>
              <Button type="button" variant="ghost" onClick={() => setExpandSignal(prev => ({ version: (prev?.version ?? 0) + 1, open: false }))}>全部收起</Button>
            </div>
          </div>
          <div className="takeover-journal-list">
            {steps.map((activity, idx) => (
              <Activity
                key={activity.key}
                activity={activity}
                defaultExpanded={idx === steps.length - 1 && (!activity.changes || Boolean(error))}
                expandSignal={expandSignal}
                isLast={idx === steps.length - 1}
              />
            ))}
          </div>
        </section>
      )}
    </div>
  )

  if (embedded) return body

  return <Panel className="arena-themed-panel" title="AI 政策接管" subtitle={mode === 'takeover'
    ? '模型按设定间隔根据当前观测选择政策，执行并推进主世界。'
    : '自定义三方参赛策略（支持多 LLM 对战、HiGHS OGAS、Market、社会民主），在隔离分支中公平比较。'}>
    {body}
  </Panel>
}
