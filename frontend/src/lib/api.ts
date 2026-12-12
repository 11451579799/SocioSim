import type {
  AblationConfig, AiArenaEvents, ArenaResult, ChaosRequest, ChaosResult, ExogenousShock,
  IrfRequest, IrfResult, IrfSuiteResult, MesoProgress, MesoRequest, MesoResult, NationalProfileId,
  PhysicsPreset, PilotExperimentReport, PilotRequest, PolicyAnchor, PolicyPrimitives,
  AiProviderStatus, DebugLogsDto, Institutions, McpTakeoverOptions, NarrateEvents, NarrateFollowUpEvents, NarrateFollowUpRequest, NarrateRequest, SaveSlotSummary, SqlResult, StateSnapshotDto, TakeoverEvents, WorldPhysics,
} from './types'

export interface ScenarioImportRequest {
  name?: string
  description?: string
  seed?: number
  warmup_ticks?: number
  suite?: string
  calibration_profile?: NationalProfileId
  physics_preset?: PhysicsPreset
  school?: string
  physics?: WorldPhysics
  institutions?: Institutions
  ablation?: AblationConfig
  policy?: PolicyPrimitives
  policy_patch?: Record<string, unknown>
  smart_shock_enabled?: boolean
  initial_shock?: { shock: ExogenousShock; duration?: number }
  scheduled_shocks?: { at_tick?: number; offset_ticks?: number; shock: ExogenousShock; duration?: number }[]
}

interface MutationRoutes {
  '/api/step': [{ ticks: number }, StateSnapshotDto]
  '/api/policy': [{ policy: PolicyPrimitives }, StateSnapshotDto]
  '/api/anchor': [{ anchor: PolicyAnchor }, StateSnapshotDto]
  '/api/shock': [{ shock: ExogenousShock; duration: number }, StateSnapshotDto]
  '/api/shock/auto': [{ enabled: boolean }, StateSnapshotDto]
  '/api/ablation': [{ ablation: AblationConfig }, StateSnapshotDto]
  '/api/audit': [{ sector_index: number; intensity: number }, { report: string; state: StateSnapshotDto }]
  '/api/guidance': [{ monthly_inflation_target: number }, StateSnapshotDto]
  '/api/memo': [{ note: string }, StateSnapshotDto]
  '/api/pilot/compare': [PilotRequest, { baseline: PilotExperimentReport; intervention: PilotExperimentReport; state: StateSnapshotDto }]
  '/api/reset': [{ seed: number; warmup_ticks: number; suite?: string; calibration_profile?: NationalProfileId }, StateSnapshotDto]
  '/api/scenario/import': [ScenarioImportRequest, StateSnapshotDto]
  '/api/physics': [{ physics: WorldPhysics }, StateSnapshotDto]
  '/api/physics/preset': [{ preset: PhysicsPreset }, StateSnapshotDto]
  '/api/physics/suite': [{ suite: string }, StateSnapshotDto]
  '/api/physics/school': [{ school: string }, StateSnapshotDto]
  '/api/institutions': [{ institutions: Institutions }, StateSnapshotDto]
  '/api/saves/restore': [{ id: string }, StateSnapshotDto]
}

interface QueryRoutes {
  '/api/arena': [{ ticks: number; shock?: ExogenousShock }, ArenaResult]
  '/api/sql': [{ sql: string }, SqlResult]
  '/api/chaos/run': [ChaosRequest, ChaosResult]
  '/api/meso/run': [MesoRequest, MesoResult]
  '/api/saves': [{ label?: string }, { saved: SaveSlotSummary; saves: SaveSlotSummary[] }]
  '/api/saves/delete': [{ id: string }, SaveSlotSummary[]]
  '/api/irf/run': [IrfRequest, IrfResult]
  '/api/irf/suite': [{ horizon_months?: number; shock_duration_months?: number; disable_policy_lag?: boolean; calibration_profile?: string }, IrfSuiteResult]
}

type Routes = MutationRoutes & QueryRoutes
export type MutationPath = keyof MutationRoutes
export type QueryPath = keyof QueryRoutes
export type ApiBody<P extends keyof Routes> = Routes[P][0]
export type ApiResult<P extends keyof Routes> = Routes[P][1]

export class ApiError extends Error {
  readonly status: number

  constructor(status: number, message: string) {
    super(message)
    this.status = status
    this.name = 'ApiError'
  }
}

const legacyCreditNames = {
  endogenous_deposit_creation: 'EndogenousDepositCreation',
  reserve_constrained_loanable_funds: 'ReserveConstrainedLoanableFunds',
  state_quota_priority: 'StateQuotaPriority',
} satisfies Record<WorldPhysics['credit_regime'], string>
const creditRegimes = Object.keys(legacyCreditNames) as WorldPhysics['credit_regime'][]
let legacyCreditWire = false

function normalizeSnapshot(value: unknown): unknown {
  if (!value || typeof value !== 'object' || !('world_physics' in value)) return value
  const physics = value.world_physics
  if (!physics || typeof physics !== 'object' || !('credit_regime' in physics)) return value
  const regime = creditRegimes.find((key) => legacyCreditNames[key] === physics.credit_regime)
  if (regime) {
    // Some Rust releases serialize the reused CreditRegime enum as PascalCase.
    legacyCreditWire = true
    return { ...value, world_physics: { ...physics, credit_regime: regime } }
  }
  if (creditRegimes.some((key) => key === physics.credit_regime)) legacyCreditWire = false
  return value
}

async function request<T>(path: string, options: RequestInit): Promise<T> {
  let response: Response
  try {
    response = await fetch(path, { cache: 'no-store', ...options })
  } catch {
    throw new ApiError(0, '无法连接本地 Rust 服务')
  }
  const payload: unknown = await response.json().catch(() => undefined)
  if (payload && typeof payload === 'object' && 'error' in payload && typeof payload.error === 'string') {
    throw new ApiError(response.status, payload.error)
  }
  if (!response.ok) throw new ApiError(response.status, `HTTP ${response.status} · ${path}`)
  if (!payload || typeof payload !== 'object') {
    throw new ApiError(response.status, `无效的 JSON 响应 · ${path}`)
  }
  if ('state' in payload) return { ...payload, state: normalizeSnapshot(payload.state) } as T
  if ('context' in payload) return { ...payload, context: normalizeSnapshot(payload.context) } as T
  return normalizeSnapshot(payload) as T
}

export function getState(): Promise<StateSnapshotDto> {
  return request('/api/state', {})
}

// Only the wire response may be partial. Consumers (including charts and
// the narrator) always receive the entire history, even after a restore.
export async function stepFrom(previous: StateSnapshotDto, ticks: number): Promise<StateSnapshotDto> {
  const reply = await request<StateSnapshotDto & { history_start?: number }>('/api/step', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ ticks, history_cursor: previous.history_cursor }),
  })
  const { history_start, ...snapshot } = reply
  if (history_start === undefined) return snapshot
  const history = previous.report_history
  if (!previous.history_cursor || history_start !== history.length || previous.world_seed !== snapshot.world_seed) {
    // The step has already run. Resync without repeating the mutation.
    return getState()
  }
  snapshot.report_history = history.concat(snapshot.report_history)
  snapshot.latest_report = snapshot.report_history.at(-1) ?? null
  return snapshot
}

export function getAiProvider(signal?: AbortSignal): Promise<AiProviderStatus> {
  return request('/api/ai/provider', { signal })
}

export function saveAiProvider(
  config: { id?: string; name?: string; base_url: string; model: string; api_key?: string | null; models?: string[] },
  signal?: AbortSignal,
): Promise<AiProviderStatus> {
  return request('/api/ai/provider', {
    method: 'POST', signal, headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(config),
  })
}

export function selectAiProvider(id: string, signal?: AbortSignal): Promise<AiProviderStatus> {
  return request('/api/ai/provider/select', {
    method: 'POST', signal, headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ id }),
  })
}

export function deleteAiProvider(id: string, signal?: AbortSignal): Promise<AiProviderStatus> {
  return request('/api/ai/provider/delete', {
    method: 'POST', signal, headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ id }),
  })
}

export function fetchAiProviderModels(
  config: { id?: string; base_url?: string; api_key?: string | null },
  signal?: AbortSignal,
): Promise<{ models: string[]; provider: AiProviderStatus }> {
  return request('/api/ai/provider/models', {
    method: 'POST', signal, headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(config),
  })
}

export function getDebugLogs(): Promise<DebugLogsDto> {
  return request('/api/debug/logs', {})
}

export function setDebugLogging(enabled: boolean): Promise<DebugLogsDto> {
  return request('/api/debug/logging', {
    method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ enabled }),
  })
}

export function post<P extends keyof Routes>(path: P, body: ApiBody<P>, signal?: AbortSignal): Promise<ApiResult<P>> {
  const payload = legacyCreditWire && 'physics' in body && body.physics
    ? { ...body, physics: { ...body.physics, credit_regime: legacyCreditNames[body.physics.credit_regime] } }
    : body
  return request(path, {
    method: 'POST',
    signal,
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  })
}

interface StreamRoutes {
  '/api/meso/stream': [MesoRequest, { progress: MesoProgress; result: MesoResult }]
  '/api/ai/takeover/stream': [McpTakeoverOptions, TakeoverEvents]
  '/api/ai/arena/stream': [McpTakeoverOptions, AiArenaEvents]
  '/api/ai/narrate/stream': [NarrateRequest, NarrateEvents]
  '/api/ai/narrate/followup/stream': [NarrateFollowUpRequest, NarrateFollowUpEvents]
}

type StreamEvents<P extends keyof StreamRoutes> = StreamRoutes[P][1]
export type StreamEvent<Events> = { [K in keyof Events]: { event: K; data: Events[K] } }[keyof Events]

export async function stream<P extends keyof StreamRoutes>(
  path: P,
  body: StreamRoutes[P][0],
  onEvent: (event: StreamEvent<StreamEvents<P>>) => void,
  signal?: AbortSignal,
): Promise<StreamEvents<P>['result']> {
  const response = await fetch(path, {
    method: 'POST',
    cache: 'no-store',
    headers: { 'Content-Type': 'application/json', Accept: 'text/event-stream' },
    body: JSON.stringify(body),
    signal,
  })
  if (!response.ok || !response.body) {
    const problem = await response.json().catch(() => undefined) as { error?: string } | undefined
    throw new ApiError(response.status, problem?.error ?? `HTTP ${response.status} · ${path}`)
  }
  const reader = response.body.pipeThrough(new TextDecoderStream()).getReader()
  let fragments: string[] = []
  let lines: string[] = []
  let name = ''
  let result: StreamEvents<P>['result'] | undefined

  function parseLine(raw: string) {
    const line = raw.endsWith('\r') ? raw.slice(0, -1) : raw
    if (line.startsWith('event:')) { name = line.slice(6).trim(); return }
    if (line.startsWith('data:')) { lines.push(line.slice(5).replace(/^ /, '')); return }
    if (line || !lines.length) return
    const data = JSON.parse(lines.join('\n'))
    if (name === 'error') throw new ApiError(response.status, data.error ?? '推演中断')
    if (name === 'result') result = data
    if (name === 'policy' && data.snapshot) data.snapshot = normalizeSnapshot(data.snapshot)
    onEvent({ event: name, data } as StreamEvent<StreamEvents<P>>)
    lines = []
    name = ''
  }

  try {
    for (;;) {
      const { value, done } = await reader.read()
      if (done) break
      const incoming = value.split('\n')
      fragments.push(incoming[0])
      if (incoming.length === 1) continue
      parseLine(fragments.join(''))
      for (const line of incoming.slice(1, -1)) parseLine(line)
      fragments = [incoming.at(-1)!]
    }
  } finally {
    await reader.cancel().catch(() => undefined)
    reader.releaseLock()
  }
  if (!result) throw new ApiError(response.status, '进度流中断，未收到完成结果')
  return result
}
