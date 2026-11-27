import { create } from 'zustand'
import { ApiError, getState, post, stream } from './api'
import type { ApiBody, ApiResult, MutationPath, QueryPath, StreamEvent } from './api'
import type { PilotExperimentReport, PilotRequest, StateSnapshotDto, TakeoverEvents } from './types'

type Speed = 1 | 2 | 4
type ToastTone = 'success' | 'error' | 'info'
export type Theme = 'obsidian' | 'daylight'
export type Workbench = 'cockpit' | 'terminal' | 'spatial' | 'arena' | 'chaos' | 'contagion'
export const WORLD_SEEDS = [42, 77, 2026] as const
export const WARMUP_TICKS = 24

export interface PilotComparison {
  seed: number
  tick: number
  baseline: PilotExperimentReport
  intervention: PilotExperimentReport
}

type MutationOptions = { quiet?: boolean }

interface SessionStore {
  snapshot: StateSnapshotDto | null
  tab: Workbench
  theme: Theme
  selectedSector: number
  busy: number
  loading: boolean
  connectionError: string | null
  playing: boolean
  speed: Speed
  toasts: { id: number; message: string; tone: ToastTone }[]
  setTab: (tab: Workbench) => void
  setTheme: (theme: Theme) => void
  selectSector: (index: number) => void
  setPlaying: (playing: boolean) => void
  setSpeed: (speed: Speed) => void
  dismissToast: (id: number) => void
}

export const useSession = create<SessionStore>((set, get) => ({
  snapshot: null,
  tab: 'cockpit',
  theme: document.documentElement.dataset.theme === 'daylight' ? 'daylight' : 'obsidian',
  selectedSector: 0,
  busy: 0,
  loading: false,
  connectionError: null,
  playing: false,
  speed: 1,
  toasts: [],
  setTab: (tab) => set({ tab }),
  setTheme: (theme) => {
    document.documentElement.dataset.theme = theme
    document.querySelector('meta[name="theme-color"]')?.setAttribute('content', theme === 'daylight' ? '#F5F2EB' : '#090B10')
    try { localStorage.setItem('sociosim-theme', theme) } catch { /* The current session still updates. */ }
    set({ theme })
  },
  selectSector: (selectedSector) => set({ selectedSector }),
  setPlaying: (playing) => set({ playing: playing && get().snapshot?.ledger.exact_conservation_ok === true }),
  setSpeed: (speed) => set({ speed }),
  dismissToast: (id) => set((state) => ({ toasts: state.toasts.filter((toast) => toast.id !== id) })),
}))

let toastCount = 0
let queue: Promise<unknown> = Promise.resolve()

export function notify(message: string, tone: ToastTone = 'info') {
  if (!message) return
  const id = ++toastCount
  useSession.setState((state) => ({ toasts: [...state.toasts.slice(-2), { id, message, tone }] }))
}

export function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

function commit(snapshot: StateSnapshotDto) {
  if (!snapshot.ledger || !snapshot.world_physics || !Array.isArray(snapshot.report_history)) {
    throw new Error('Rust 快照缺少世界配置或报告字段')
  }
  useSession.setState((state) => ({
    snapshot,
    connectionError: null,
    playing: state.playing && snapshot.ledger.exact_conservation_ok,
  }))
}

function queued<T>(task: () => Promise<T>, visible = true): Promise<T> {
  if (!visible) {
    const result = queue.then(task)
    queue = result.catch(() => undefined)
    return result
  }
  useSession.setState((state) => ({ busy: state.busy + 1 }))
  const result = queue.then(task)
  const tracked = result.finally(() => useSession.setState((state) => ({ busy: state.busy - 1 })))
  queue = tracked.catch(() => undefined)
  return tracked
}

export async function loadState() {
  if (useSession.getState().loading) return
  useSession.setState({ loading: true, connectionError: null })
  try {
    await queued(async () => commit(await getState()))
  } catch (error) {
    useSession.setState({ connectionError: errorMessage(error), playing: false })
  } finally {
    useSession.setState({ loading: false })
  }
}

function mutationSnapshot(reply: ApiResult<MutationPath>): StateSnapshotDto | null {
  return 'state' in reply ? reply.state : reply
}

export function mutate<P extends MutationPath>(
  path: P,
  input: ApiBody<P> | ((snapshot: StateSnapshotDto) => ApiBody<P>),
  options: MutationOptions = {},
): Promise<ApiResult<P>> {
  if (path === '/api/reset') useSession.getState().setPlaying(false)
  return queued(async () => {
    try {
      const { snapshot } = useSession.getState()
      if (!snapshot) throw new Error('等待 Rust 世界快照')
      const reply = await post(path, typeof input === 'function' ? input(snapshot) : input)
      const next = mutationSnapshot(reply)
      if (next) {
        commit(next)
        if (!options.quiet) notify(next.status_message, 'success')
      }
      return reply
    } catch (error) {
      if (error instanceof ApiError && error.status === 0) useSession.setState({ connectionError: error.message, playing: false })
      if (!options.quiet) notify(errorMessage(error), 'error')
      throw error
    }
  }, path !== '/api/step' || !options.quiet)
}

export function query<P extends QueryPath>(path: P, input: ApiBody<P>): Promise<ApiResult<P>> {
  return post(path, input)
}

export function runTakeover(input: { ticks: number; model?: string }, onEvent: (event: StreamEvent<TakeoverEvents>) => void, signal?: AbortSignal) {
  useSession.getState().setPlaying(false)
  return queued(() => stream('/api/ai/takeover/stream', input, (event) => {
    if (event.event === 'policy' && event.data.snapshot) commit(event.data.snapshot)
    onEvent(event)
  }, signal))
}

export function runPilotComparison(input: PilotRequest): Promise<PilotComparison> {
  return queued(async () => {
    const baseline = await post('/api/pilot', { sector_index: input.sector_index, horizon_ticks: input.horizon_ticks })
    commit(baseline.state)
    const intervention = await post('/api/pilot', input)
    commit(intervention.state)
    if (baseline.state.tick !== intervention.state.tick || baseline.state.world_seed !== intervention.state.world_seed) {
      throw new Error('两组试点的世界基线已变化，请重新运行')
    }
    notify(intervention.state.status_message, 'success')
    return { seed: intervention.state.world_seed, tick: intervention.state.tick, baseline: baseline.pilot, intervention: intervention.pilot }
  })
}

export function resetWorld(seed: number) {
  return mutate('/api/reset', { seed, warmup_ticks: WARMUP_TICKS })
}
