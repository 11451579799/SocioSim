import { create } from 'zustand'
import { ApiError, stream } from './api'
import { errorMessage, notify } from './store'
import type {
  ExogenousShock,
  NarrativeEntry,
  NarrativeStyle,
  NarrativeTriggerKind,
  PolicyPrimitives,
  StateSnapshotDto,
  TickReport,
} from './types'

export const NARRATIVE_STYLE_PRESETS: {
  id: NarrativeStyle
  label: string
  description: string
}[] = [
  {
    id: 'academic_paper',
    label: '经济学论文式',
    description: '机制拆解、存量-流量约束与政策时滞的实证归因',
  },
  {
    id: 'economic_history_doc',
    label: '经济史纪录片式',
    description: '克制写实的纪录片旁白，从产业、信贷与民生切入讲述结构转折',
  },
  {
    id: 'macro_news',
    label: '宏观财经新闻式',
    description: '真实财经口播稿语感，导语定调主线、主次分明拆解市场变化',
  },
  {
    id: 'hybrid_switch',
    label: '混合切换式',
    description: '定期归因优先新闻式，重大危机切换纪录片式，手动分析采用论文式',
  },
]

export function narrativeStyleLabel(style: NarrativeStyle): string {
  return NARRATIVE_STYLE_PRESETS.find((item) => item.id === style)?.label ?? style
}

export function narrativeTriggerLabel(trigger: NarrativeTriggerKind): string {
  switch (trigger) {
    case 'annual':
      return '定期归因'
    case 'major_event':
      return '重大经济事件'
    case 'manual':
      return '手动触发'
  }
}

type EventCategory =
  | 'shock'
  | 'gdp'
  | 'inflation'
  | 'unemployment'
  | 'shortage'
  | 'finance'
  | 'policy'

export interface PendingNarrationTrigger {
  trigger: NarrativeTriggerKind
  fromTick: number
  toTick: number
  events: string[]
}

const EVENT_COOLDOWN_TICKS = 12
const DEFAULT_INTERVAL_MONTHS = 12
const MIN_INTERVAL_MONTHS = 1
const MAX_INTERVAL_MONTHS = 60
const STORAGE_KEY = 'sociosim-narrator-settings-v1'

export function clampIntervalMonths(value: number): number {
  if (!Number.isFinite(value)) return DEFAULT_INTERVAL_MONTHS
  return Math.max(MIN_INTERVAL_MONTHS, Math.min(MAX_INTERVAL_MONTHS, Math.round(value)))
}

interface PersistedSettings {
  enabled: boolean
  style: NarrativeStyle
  providerId: string
  model: string
  intervalMonths: number
  eventTriggerEnabled: boolean
  floatingMode: boolean
}

function loadSettings(): PersistedSettings {
  const defaults: PersistedSettings = {
    enabled: true,
    style: 'hybrid_switch',
    providerId: '',
    model: '',
    intervalMonths: DEFAULT_INTERVAL_MONTHS,
    eventTriggerEnabled: true,
    floatingMode: false,
  }
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (!raw) return defaults
    const parsed = JSON.parse(raw) as Partial<PersistedSettings>
    const validStyle = NARRATIVE_STYLE_PRESETS.some((item) => item.id === parsed.style)
      ? (parsed.style as NarrativeStyle)
      : defaults.style
    return {
      enabled: typeof parsed.enabled === 'boolean' ? parsed.enabled : defaults.enabled,
      style: validStyle,
      providerId: typeof parsed.providerId === 'string' ? parsed.providerId : '',
      model: typeof parsed.model === 'string' ? parsed.model : '',
      intervalMonths:
        typeof parsed.intervalMonths === 'number'
          ? clampIntervalMonths(parsed.intervalMonths)
          : defaults.intervalMonths,
      eventTriggerEnabled:
        typeof parsed.eventTriggerEnabled === 'boolean'
          ? parsed.eventTriggerEnabled
          : defaults.eventTriggerEnabled,
      floatingMode:
        typeof parsed.floatingMode === 'boolean'
          ? parsed.floatingMode
          : defaults.floatingMode,
    }
  } catch {
    return defaults
  }
}

function saveSettings(settings: PersistedSettings) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(settings))
  } catch {
    // Ignore storage quota / privacy mode errors.
  }
}

function meanArray(values: number[]): number {
  return values.length ? values.reduce((sum, v) => sum + v, 0) / values.length : 0
}

function detectPolicyPivot(prev: PolicyPrimitives, curr: PolicyPrimitives): string | null {
  const changes: string[] = []
  const dRate = curr.policy_interest_rate - prev.policy_interest_rate
  if (Math.abs(dRate) >= 0.025) {
    changes.push(`政策利率${dRate > 0 ? '上调' : '下调'} ${(Math.abs(dRate) * 100).toFixed(2)} pp`)
  }
  const dVat = curr.vat_rate - prev.vat_rate
  if (Math.abs(dVat) >= 0.08) {
    changes.push(`增值税率调整 ${(dVat * 100).toFixed(1)} pp`)
  }
  const dCorp = curr.corp_tax_rate - prev.corp_tax_rate
  if (Math.abs(dCorp) >= 0.08) {
    changes.push(`企业税率调整 ${(dCorp * 100).toFixed(1)} pp`)
  }
  const dPub = curr.public_investment_share - prev.public_investment_share
  if (Math.abs(dPub) >= 0.08) {
    changes.push(`公共投资占比调整 ${(dPub * 100).toFixed(1)} pp`)
  }
  const dAdmin = meanArray(curr.admin_price_weight) - meanArray(prev.admin_price_weight)
  if (Math.abs(dAdmin) >= 0.18) {
    changes.push(`行政定价权重变动 ${(dAdmin * 100).toFixed(1)} pp`)
  }
  const dRation = meanArray(curr.rationing_weight) - meanArray(prev.rationing_weight)
  if (Math.abs(dRation) >= 0.18) {
    changes.push(`计划配给强度变动 ${(dRation * 100).toFixed(1)} pp`)
  }
  return changes.length ? `重大政策转向：${changes.slice(0, 2).join('，')}` : null
}

export interface DetectionState {
  lastCheckedTick: number
  lastNarratedTick: number
  lastPolicy: PolicyPrimitives | null
  lastShock: ExogenousShock
  cooldowns: Partial<Record<EventCategory, number>>
  intervalMonths?: number
  eventTriggerEnabled?: boolean
}

export function detectNarrationTrigger(
  snapshot: StateSnapshotDto,
  state: DetectionState,
): {
  nextTrigger: PendingNarrationTrigger | null
  updatedCooldowns: Partial<Record<EventCategory, number>>
} {
  const history = snapshot.report_history
  if (!history.length || snapshot.tick <= state.lastCheckedTick) {
    return { nextTrigger: null, updatedCooldowns: state.cooldowns }
  }

  const interval = clampIntervalMonths(state.intervalMonths ?? DEFAULT_INTERVAL_MONTHS)
  const eventTriggerEnabled = state.eventTriggerEnabled ?? true

  const shockLabel = (shock: ExogenousShock) =>
    snapshot.shock_options.find((item) => item.id === shock)?.label_zh ?? shock

  const cooldowns: Partial<Record<EventCategory, number>> = { ...state.cooldowns }
  const canFire = (category: EventCategory, tick: number) => {
    const last = cooldowns[category]
    return last === undefined || tick - last >= EVENT_COOLDOWN_TICKS
  }

  const newReports: TickReport[] = []
  let prevReport: TickReport | undefined
  for (const report of history) {
    if (report.tick <= state.lastCheckedTick) {
      prevReport = report
    } else {
      newReports.push(report)
    }
  }
  if (!newReports.length) {
    return { nextTrigger: null, updatedCooldowns: cooldowns }
  }

  const events: string[] = []
  const seenCategories = new Set<EventCategory>()
  const pushEvent = (category: EventCategory, tick: number, label: string) => {
    if (seenCategories.has(category)) return
    seenCategories.add(category)
    cooldowns[category] = tick
    events.push(label)
  }

  if (eventTriggerEnabled) {
    let runningPrev = prevReport
    let prevShock = state.lastShock
    for (const report of newReports) {
      if (report.active_shock !== 'None' && report.active_shock !== prevShock) {
        pushEvent('shock', report.tick, `外生冲击爆发：${shockLabel(report.active_shock)}`)
      }
      prevShock = report.active_shock

      if (runningPrev && runningPrev.real_gdp > 1e-6 && canFire('gdp', report.tick)) {
        const gdpPct = ((report.real_gdp - runningPrev.real_gdp) / runningPrev.real_gdp) * 100
        if (gdpPct <= -6.0 || gdpPct >= 8.0) {
          pushEvent(
            'gdp',
            report.tick,
            `实际 GDP 剧烈波动 (${gdpPct >= 0 ? '+' : ''}${gdpPct.toFixed(1)}%)`,
          )
        }
      }

      const dInf = runningPrev ? report.inflation_monthly - runningPrev.inflation_monthly : 0
      const crossedInflation =
        Math.abs(report.inflation_monthly) >= 0.035 &&
        (!runningPrev || Math.abs(runningPrev.inflation_monthly) < 0.035)
      if (canFire('inflation', report.tick) && (crossedInflation || Math.abs(dInf) >= 0.025)) {
        pushEvent(
          'inflation',
          report.tick,
          `月度通胀剧烈异动 (${(report.inflation_monthly * 100).toFixed(2)}%)`,
        )
      }

      const dUnemp = runningPrev ? report.unemployment_rate - runningPrev.unemployment_rate : 0
      const crossedUnemployment =
        report.unemployment_rate >= 0.15 && (!runningPrev || runningPrev.unemployment_rate < 0.15)
      if (canFire('unemployment', report.tick) && (crossedUnemployment || dUnemp >= 0.03)) {
        pushEvent(
          'unemployment',
          report.tick,
          `失业率显著攀升至 ${(report.unemployment_rate * 100).toFixed(1)}%`,
        )
      }

      const dShort = runningPrev ? report.shortage_ratio - runningPrev.shortage_ratio : 0
      const crossedShortage =
        report.shortage_ratio >= 0.25 && (!runningPrev || runningPrev.shortage_ratio < 0.25)
      if (canFire('shortage', report.tick) && (crossedShortage || dShort >= 0.1)) {
        pushEvent(
          'shortage',
          report.tick,
          `商品供需严重短缺 (${(report.shortage_ratio * 100).toFixed(1)}%)`,
        )
      }

      const stockPct =
        runningPrev && runningPrev.finance.stock_index > 1e-6
          ? ((report.finance.stock_index - runningPrev.finance.stock_index) /
              runningPrev.finance.stock_index) *
            100
          : 0
      const crossedStress =
        report.finance.financial_stress_index >= 0.65 &&
        (!runningPrev || runningPrev.finance.financial_stress_index < 0.65)
      const crossedPonzi =
        report.finance.minsky_ponzi_share >= 0.55 &&
        (!runningPrev || runningPrev.finance.minsky_ponzi_share < 0.55)
      const breachedCar =
        report.bank_car < snapshot.policy.car_minimum &&
        (!runningPrev || runningPrev.bank_car >= snapshot.policy.car_minimum)
      const breachedLcr =
        report.bank_lcr < snapshot.policy.lcr_minimum &&
        (!runningPrev || runningPrev.bank_lcr >= snapshot.policy.lcr_minimum)
      const stockSwing = Math.abs(stockPct) >= 20
      if (
        canFire('finance', report.tick) &&
        (crossedStress || crossedPonzi || breachedCar || breachedLcr || stockSwing)
      ) {
        const detail = stockSwing
          ? `股指剧烈震荡 ${stockPct >= 0 ? '+' : ''}${stockPct.toFixed(1)}%`
          : breachedCar
            ? `银行资本充足率跌破监管底线 (${(report.bank_car * 100).toFixed(1)}%)`
            : breachedLcr
              ? `银行流动性覆盖率跌破监管底线 (${(report.bank_lcr * 100).toFixed(1)}%)`
              : crossedPonzi
                ? `明斯基庞氏融资占比升至 ${(report.finance.minsky_ponzi_share * 100).toFixed(1)}%`
                : `金融压力突破警戒 (${report.finance.financial_stress_index.toFixed(2)})`
        pushEvent('finance', report.tick, detail)
      }

      runningPrev = report
    }
  }

  const latest = newReports[newReports.length - 1]
  if (eventTriggerEnabled && state.lastPolicy && canFire('policy', latest.tick)) {
    const pivot = detectPolicyPivot(state.lastPolicy, snapshot.policy)
    if (pivot) {
      pushEvent('policy', latest.tick, pivot)
    }
  }

  const baselineTick = Math.max(0, state.lastNarratedTick)
  const fromTick = Math.max(1, baselineTick + 1, latest.tick - interval + 1)

  if (events.length > 0) {
    return {
      nextTrigger: {
        trigger: 'major_event',
        fromTick,
        toTick: latest.tick,
        events,
      },
      updatedCooldowns: cooldowns,
    }
  }

  const crossedPeriodicBoundary =
    Math.floor(latest.tick / interval) > Math.floor(baselineTick / interval) ||
    latest.tick - baselineTick >= interval
  if (crossedPeriodicBoundary) {
    const periodicFromTick = Math.max(1, latest.tick - interval + 1)
    const simYear = Math.floor((latest.tick - 1) / 12) + 1
    const periodicLabel =
      interval === 12
        ? `第 ${simYear} 年度宏观归因例评`
        : `每 ${interval} 月定期宏观归因（T${periodicFromTick}–T${latest.tick}）`
    return {
      nextTrigger: {
        trigger: 'annual',
        fromTick: periodicFromTick,
        toTick: latest.tick,
        events: [periodicLabel],
      },
      updatedCooldowns: cooldowns,
    }
  }

  return { nextTrigger: null, updatedCooldowns: cooldowns }
}

function extractHeadline(content: string, fallback: string): string {
  const firstLine = content
    .split(/\r?\n/)
    .map((line) => line.trim())
    .find((line) => line.length > 0)
  if (!firstLine) return fallback
  return firstLine.replace(/^#+\s*/, '').slice(0, 48)
}

function isUnconfiguredError(failure: unknown, message: string): boolean {
  if (failure instanceof ApiError && failure.status === 503) return true
  return /configure the model|provider profile not found|not configured|尚未配置|未配置/i.test(
    message,
  )
}

interface NarratorStore {
  enabled: boolean
  style: NarrativeStyle
  providerId: string
  model: string
  intervalMonths: number
  eventTriggerEnabled: boolean
  floatingMode: boolean
  entries: NarrativeEntry[]
  unreadCount: number
  streaming: boolean
  activeCount: number
  error: string
  worldSeed: number | null
  drawerOpen: boolean
  latestSnapshot: StateSnapshotDto | null
  lastCheckedTick: number
  lastNarratedTick: number
  lastPolicy: PolicyPrimitives | null
  lastShock: ExogenousShock
  cooldowns: Partial<Record<EventCategory, number>>
  activeAborts: Record<string, AbortController>
  setEnabled: (enabled: boolean) => void
  setStyle: (style: NarrativeStyle) => void
  setProviderSelection: (providerId: string, model: string) => void
  setIntervalMonths: (months: number) => void
  setEventTriggerEnabled: (enabled: boolean) => void
  setFloatingMode: (floating: boolean) => void
  setDrawerOpen: (open: boolean) => void
  markRead: () => void
  clearEntries: () => void
  cancel: () => void
  cancelEntry: (id: string) => void
  observeSnapshot: (snapshot: StateSnapshotDto | null, drawerOpen: boolean) => void
  triggerManual: (snapshot: StateSnapshotDto | null) => void
  askFollowUp: (entryId: string, question: string) => void
  cancelFollowUp: (entryId: string, followUpId: string) => void
}

let entrySeq = 0
let followUpSeq = 0

const initialSettings = loadSettings()

export const useNarrator = create<NarratorStore>((set, get) => {
  function registerAbort(key: string, controller: AbortController) {
    set((state) => {
      const activeAborts = { ...state.activeAborts, [key]: controller }
      const activeCount = Object.keys(activeAborts).length
      return { activeAborts, activeCount, streaming: activeCount > 0 }
    })
  }

  function releaseAbort(key: string) {
    set((state) => {
      if (!(key in state.activeAborts)) return state
      const { [key]: _, ...rest } = state.activeAborts
      const activeCount = Object.keys(rest).length
      return { activeAborts: rest, activeCount, streaming: activeCount > 0 }
    })
  }

  function runTrigger(
    snapshot: StateSnapshotDto,
    reqTrigger: PendingNarrationTrigger,
  ) {
    const { style, providerId, model, entries } = get()
    const priorDone = entries
      .filter(
        (item) =>
          item.status === 'done' &&
          item.content.trim().length > 0 &&
          item.toTick <= reqTrigger.toTick,
      )
      .slice(0, 5)
      .reverse()
    const previousDone = priorDone[priorDone.length - 1]
    const priorNarratives = priorDone.map((item) => ({
      from_tick: item.fromTick,
      to_tick: item.toTick,
      sim_year: item.simYear,
      effective_style: item.effectiveStyle,
      events: item.events,
      content: item.content,
    }))
    const controller = new AbortController()
    const id = `narr-${++entrySeq}`
    const initialEntry: NarrativeEntry = {
      id,
      createdAt: new Date().toLocaleTimeString('zh-CN', { hour12: false }),
      worldSeed: snapshot.world_seed,
      fromTick: reqTrigger.fromTick,
      toTick: reqTrigger.toTick,
      simYear: Math.floor((reqTrigger.toTick - 1) / 12) + 1,
      requestedStyle: style,
      effectiveStyle: style,
      trigger: reqTrigger.trigger,
      model: model || '当前接口默认模型',
      events: reqTrigger.events,
      content: '',
      reasoning: '',
      status: 'streaming',
      followUps: [],
    }

    set((state) => ({
      error: '',
      lastNarratedTick: Math.max(state.lastNarratedTick, reqTrigger.toTick),
      entries: [initialEntry, ...state.entries].slice(0, 30),
    }))
    registerAbort(id, controller)

    const updateEntry = (patch: Partial<NarrativeEntry> | ((curr: NarrativeEntry) => NarrativeEntry)) => {
      set((state) => ({
        entries: state.entries.map((item) => {
          if (item.id !== id) return item
          return typeof patch === 'function' ? patch(item) : { ...item, ...patch }
        }),
      }))
    }

    void stream(
      '/api/ai/narrate/stream',
      {
        style,
        trigger: reqTrigger.trigger,
        provider_id: providerId || undefined,
        model: model || undefined,
        from_tick: reqTrigger.fromTick,
        to_tick: reqTrigger.toTick,
        events: reqTrigger.events,
        previous_summary: previousDone?.content.slice(0, 280),
        prior_narratives: priorNarratives,
      },
      (event) => {
        if (event.event === 'started') {
          updateEntry({
            model: event.data.model,
            fromTick: event.data.from_tick,
            toTick: event.data.to_tick,
            simYear: event.data.sim_year,
            requestedStyle: event.data.requested_style,
            effectiveStyle: event.data.effective_style,
            events: event.data.events,
            metrics: event.data.metrics,
          })
        } else if (event.event === 'thinking') {
          updateEntry((curr) => ({ ...curr, reasoning: curr.reasoning + event.data.text }))
        } else if (event.event === 'delta') {
          updateEntry((curr) => ({ ...curr, content: curr.content + event.data.text }))
        }
      },
      controller.signal,
    )
      .then((result) => {
        updateEntry({
          model: result.model,
          fromTick: result.from_tick,
          toTick: result.to_tick,
          simYear: result.sim_year,
          effectiveStyle: result.effective_style,
          metrics: result.metrics,
          content: result.content,
          status: 'done',
        })
        if (!get().drawerOpen && reqTrigger.trigger !== 'manual') {
          const headline = extractHeadline(result.content, narrativeTriggerLabel(reqTrigger.trigger))
          set((state) => ({ unreadCount: state.unreadCount + 1 }))
          notify(`市场归因 · ${headline}`, 'info')
        }
      })
      .catch((failure: unknown) => {
        if (controller.signal.aborted) {
          updateEntry((curr) => ({
            ...curr,
            status: curr.content ? 'done' : 'error',
            error: curr.content ? undefined : '已手动停止生成',
          }))
          return
        }
        const message = errorMessage(failure)
        const unconfigured = isUnconfiguredError(failure, message)
        if (unconfigured && reqTrigger.trigger !== 'manual') {
          get().setEnabled(false)
          const friendly =
            '检测到尚未配置 AI/MCP 接口或模型，已自动关闭自动归因触发；配置完成后可重新开启。'
          set((state) => ({
            entries: state.entries.filter((item) => item.id !== id),
            error: friendly,
          }))
          notify('未配置 AI/MCP 接口，已自动关闭市场归因自动触发', 'info')
          return
        }
        const friendly = unconfigured
          ? '尚未配置 AI 提供方或模型，请在「市场归因」抽屉或「AI 提供方」中配置后使用。'
          : message
        updateEntry({ status: 'error', error: friendly })
        set({ error: friendly })
        if (reqTrigger.trigger === 'manual') {
          notify(friendly, 'error')
        }
      })
      .finally(() => {
        releaseAbort(id)
      })
  }

  return {
    ...initialSettings,
    entries: [],
    unreadCount: 0,
    streaming: false,
    activeCount: 0,
    error: '',
    worldSeed: null,
    drawerOpen: false,
    latestSnapshot: null,
    lastCheckedTick: 0,
    lastNarratedTick: 0,
    lastPolicy: null,
    lastShock: 'None',
    cooldowns: {},
    activeAborts: {},

    setEnabled: (enabled) => {
      const { style, providerId, model, intervalMonths, eventTriggerEnabled, floatingMode } = get()
      saveSettings({
        enabled,
        style,
        providerId,
        model,
        intervalMonths,
        eventTriggerEnabled,
        floatingMode,
      })
      set({ enabled })
    },

    setStyle: (style) => {
      const { enabled, providerId, model, intervalMonths, eventTriggerEnabled, floatingMode } = get()
      saveSettings({
        enabled,
        style,
        providerId,
        model,
        intervalMonths,
        eventTriggerEnabled,
        floatingMode,
      })
      set({ style })
    },

    setProviderSelection: (providerId, model) => {
      const { enabled, style, intervalMonths, eventTriggerEnabled, floatingMode } = get()
      saveSettings({
        enabled,
        style,
        providerId,
        model,
        intervalMonths,
        eventTriggerEnabled,
        floatingMode,
      })
      set({ providerId, model })
    },

    setIntervalMonths: (months) => {
      const intervalMonths = clampIntervalMonths(months)
      const { enabled, style, providerId, model, eventTriggerEnabled, floatingMode } = get()
      saveSettings({
        enabled,
        style,
        providerId,
        model,
        intervalMonths,
        eventTriggerEnabled,
        floatingMode,
      })
      set({ intervalMonths })
    },

    setEventTriggerEnabled: (eventTriggerEnabled) => {
      const { enabled, style, providerId, model, intervalMonths, floatingMode } = get()
      saveSettings({
        enabled,
        style,
        providerId,
        model,
        intervalMonths,
        eventTriggerEnabled,
        floatingMode,
      })
      set({ eventTriggerEnabled })
    },

    setFloatingMode: (floatingMode) => {
      const { enabled, style, providerId, model, intervalMonths, eventTriggerEnabled } = get()
      saveSettings({
        enabled,
        style,
        providerId,
        model,
        intervalMonths,
        eventTriggerEnabled,
        floatingMode,
      })
      set({ floatingMode })
    },

    setDrawerOpen: (drawerOpen) =>
      set((state) => ({
        drawerOpen,
        unreadCount: drawerOpen ? 0 : state.unreadCount,
      })),

    markRead: () => set({ unreadCount: 0 }),

    clearEntries: () => set({ entries: [], unreadCount: 0, error: '' }),

    cancel: () => {
      for (const controller of Object.values(get().activeAborts)) {
        controller.abort()
      }
    },

    cancelEntry: (id) => {
      get().activeAborts[id]?.abort()
    },

    observeSnapshot: (snapshot, drawerOpen) => {
      if (!snapshot) return
      const current = get()
      set({ latestSnapshot: snapshot, drawerOpen })
      if (current.worldSeed === null || snapshot.world_seed !== current.worldSeed || snapshot.tick < current.lastCheckedTick) {
        for (const controller of Object.values(current.activeAborts)) {
          controller.abort()
        }
        set({
          worldSeed: snapshot.world_seed,
          lastCheckedTick: snapshot.tick,
          lastNarratedTick: snapshot.tick,
          lastPolicy: snapshot.policy,
          lastShock: snapshot.active_shock,
          cooldowns: {},
        })
        return
      }
      if (snapshot.tick === current.lastCheckedTick) return

      const { nextTrigger, updatedCooldowns } = detectNarrationTrigger(snapshot, {
        lastCheckedTick: current.lastCheckedTick,
        lastNarratedTick: current.lastNarratedTick,
        lastPolicy: current.lastPolicy,
        lastShock: current.lastShock,
        cooldowns: current.cooldowns,
        intervalMonths: current.intervalMonths,
        eventTriggerEnabled: current.eventTriggerEnabled,
      })

      set({
        lastCheckedTick: snapshot.tick,
        lastPolicy: snapshot.policy,
        lastShock: snapshot.active_shock,
        cooldowns: updatedCooldowns,
      })

      if (!current.enabled || !nextTrigger) return
      runTrigger(snapshot, nextTrigger)
    },

    triggerManual: (snapshot) => {
      if (!snapshot || !snapshot.report_history.length) {
        notify('当前尚无仿真月报可供归因', 'info')
        return
      }
      set({ latestSnapshot: snapshot })
      const windowMonths = Math.min(get().intervalMonths, 24)
      const fromTick = Math.max(1, snapshot.tick - windowMonths + 1)
      runTrigger(snapshot, {
        trigger: 'manual',
        fromTick,
        toTick: snapshot.tick,
        events: snapshot.active_shock !== 'None'
          ? [
              `当前冲击：${
                snapshot.shock_options.find((item) => item.id === snapshot.active_shock)?.label_zh ??
                snapshot.active_shock
              }`,
            ]
          : ['当前市场阶段归因讲述'],
      })
    },

    askFollowUp: (entryId, rawQuestion) => {
      const question = rawQuestion.trim()
      if (!question) return
      const entry = get().entries.find((item) => item.id === entryId)
      if (!entry || entry.status === 'streaming') return

      const { providerId, model } = get()
      const followUpId = `fu-${++followUpSeq}`
      const abortKey = `${entryId}:${followUpId}`
      const controller = new AbortController()
      const history = entry.followUps
        .filter((item) => item.status === 'done' && item.answer.trim().length > 0)
        .flatMap((item) => [
          { role: 'user' as const, content: item.question },
          { role: 'assistant' as const, content: item.answer },
        ])

      const updateFollowUp = (
        patch:
          | Partial<NarrativeEntry['followUps'][number]>
          | ((curr: NarrativeEntry['followUps'][number]) => NarrativeEntry['followUps'][number]),
      ) => {
        set((state) => ({
          entries: state.entries.map((item) => {
            if (item.id !== entryId) return item
            return {
              ...item,
              followUps: item.followUps.map((fu) => {
                if (fu.id !== followUpId) return fu
                return typeof patch === 'function' ? patch(fu) : { ...fu, ...patch }
              }),
            }
          }),
        }))
      }

      set((state) => ({
        entries: state.entries.map((item) =>
          item.id === entryId
            ? {
                ...item,
                followUps: [
                  ...item.followUps,
                  {
                    id: followUpId,
                    question,
                    answer: '',
                    reasoning: '',
                    model: model || entry.model,
                    status: 'streaming',
                  },
                ],
              }
            : item,
        ),
      }))
      registerAbort(abortKey, controller)

      void stream(
        '/api/ai/narrate/followup/stream',
        {
          provider_id: providerId || undefined,
          model: model || undefined,
          style: entry.effectiveStyle,
          from_tick: entry.fromTick,
          to_tick: entry.toTick,
          events: entry.events,
          initial_content: entry.content,
          history,
          question,
        },
        (event) => {
          if (event.event === 'started') {
            updateFollowUp({ model: event.data.model })
          } else if (event.event === 'thinking') {
            updateFollowUp((curr) => ({ ...curr, reasoning: curr.reasoning + event.data.text }))
          } else if (event.event === 'delta') {
            updateFollowUp((curr) => ({ ...curr, answer: curr.answer + event.data.text }))
          }
        },
        controller.signal,
      )
        .then((result) => {
          updateFollowUp({
            model: result.model,
            answer: result.content,
            status: 'done',
          })
        })
        .catch((failure: unknown) => {
          if (controller.signal.aborted) {
            updateFollowUp((curr) => ({
              ...curr,
              status: curr.answer ? 'done' : 'error',
              error: curr.answer ? undefined : '已手动停止追问',
            }))
            return
          }
          const message = errorMessage(failure)
          updateFollowUp({ status: 'error', error: message })
        })
        .finally(() => {
          releaseAbort(abortKey)
        })
    },

    cancelFollowUp: (entryId, followUpId) => {
      get().activeAborts[`${entryId}:${followUpId}`]?.abort()
    },
  }
})
