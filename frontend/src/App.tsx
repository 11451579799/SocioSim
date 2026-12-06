import * as Tabs from '@radix-ui/react-tabs'
import * as Toast from '@radix-ui/react-toast'
import { Activity, Atom, BookOpen, Check, ChevronDown, ChevronUp, Dices, History, LayoutTemplate, Moon, Newspaper, Pause, Play, Search, ShieldCheck, Sun, X } from 'lucide-react'
import { Component, lazy, Suspense, use, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { ComponentType, ReactNode } from 'react'
import { flushSync } from 'react-dom'
import { CommandPalette } from './components/CommandPalette'
import { Badge, Banner, Button, Empty } from './components/ui'
import { WorkbenchHeading } from './components/WorkbenchHeading'
import { MagneticButton } from './components/MagneticButton'
import { SaveDrawer } from './components/SaveDrawer'
import { NarratorDrawer } from './components/NarratorDrawer'
import { InstrumentMark, Splash, shouldShowSplash } from './components/Splash'
import StageLoader from './components/StageLoader'
import { useNarrator } from './lib/narrator'
import { errorMessage, formatSpeed, loadState, MAX_SPEED, MIN_SPEED, mutate, normalizeSpeed, notify, parseWorldSeed, PLAYBACK_SPEEDS, randomWorldSeed, resetWorld, useSession } from './lib/store'
import type { Workbench } from './lib/store'
import { WorkbenchNavigation } from './lib/workbench-navigation'

const Tour = lazy(() => import('./components/Tour'))

function deferredView(load: () => Promise<{ default: ComponentType }>) {
  let request: ReturnType<typeof load> | undefined
  let ready: ComponentType | undefined
  const preload = () => request ??= load().then(module => { ready = module.default; return module })
  function View() {
    const WorkbenchView = ready ?? use(preload()).default
    return <WorkbenchView />
  }
  return { View, preload }
}

const workbenches = {
  cockpit: { title: '政经沙盘指挥台', tab: '政经指挥', description: '调整制度参数、注入外生冲击，核查国民经济账本。', view: deferredView(() => import('./views/Cockpit')) },
  terminal: { title: '宏观行情与价格对照', tab: '宏观行情', description: '追踪指数和基本面估值，比较十二部门的价格与劳动价值。', view: deferredView(() => import('./views/Terminal')) },
  spatial: { title: '空间物流与机制消融', tab: '空间与消融', description: '沿六条走廊检查物流负荷，比较部门投入关系和隔离试点。', view: deferredView(() => import('./views/Spatial')) },
  arena: { title: '制度竞技与历史回溯', tab: '竞技与回溯', description: '比较三种分配制度的推演结果，使用 DataFusion 查询历史月报。', view: deferredView(() => import('./views/Arena')) },
  chaos: { title: '混沌实验室与世界公理', tab: '混沌实验室', description: '配置世界规则，独立分析非线性模型的轨迹、稳定性与分岔。', view: deferredView(() => import('./views/Chaos')) },
  contagion: { title: '中观双边传染网络', tab: '中观传染', description: '对比供应冲击下的信用政策，逐步追查逾期发票与银行减值的来源。', view: deferredView(() => import('./views/Contagion')) },
} satisfies Record<Workbench, { title: string; tab: string; description: string; view: ReturnType<typeof deferredView> }>

const tabIds = Object.keys(workbenches) as Workbench[]
const ignoreShortcut = 'input, textarea, select, [contenteditable]:not([contenteditable="false"]), [role="slider"]'

function defaultHeadingCollapsed(tab: Workbench) {
  return tab === 'spatial' || tab === 'chaos' || tab === 'contagion'
}

let navigationVersion = 0
let navigationTransition: ViewTransition | undefined

function focusElementById(focusId: string) {
  const target = document.getElementById(focusId)
  if (!target) return false
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches
  target.focus({ preventScroll: true })
  target.scrollIntoView({ block: 'center', behavior: reduced ? 'instant' : 'smooth' })
  target.dataset.focusJump = 'true'
  window.setTimeout(() => {
    if (target.dataset.focusJump === 'true') delete target.dataset.focusJump
  }, 1600)
  return true
}

async function selectWorkbench(tab: Workbench, focusId?: string) {
  const version = ++navigationVersion
  navigationTransition?.skipTransition()
  delete document.documentElement.dataset.tabSwitching
  if (tab === useSession.getState().tab && !focusId) return
  await workbenches[tab].view.preload().catch(() => undefined)
  if (navigationVersion !== version) return

  const state = useSession.getState()
  if (focusId) {
    flushSync(() => state.setTab(tab))
    if (!focusElementById(focusId)) {
      requestAnimationFrame(() => { focusElementById(focusId) })
    }
    return
  }
  if (!document.startViewTransition || document.hidden || window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
    state.setTab(tab)
    return
  }
  document.documentElement.dataset.tabSwitching = 'true'
  const transition = document.startViewTransition(() => {
    if (navigationVersion === version) flushSync(() => useSession.getState().setTab(tab))
  })
  navigationTransition = transition
  void transition.ready.catch(() => undefined)
  void transition.finished.catch(() => undefined).finally(() => {
    if (navigationTransition === transition) {
      navigationTransition = undefined
      delete document.documentElement.dataset.tabSwitching
    }
  })
}

let stepPending = false

function tick(ticks: number, quiet = false) {
  const { snapshot, busy } = useSession.getState()
  if (!snapshot?.ledger.exact_conservation_ok || busy > 0 || stepPending) return
  stepPending = true
  void mutate('/api/step', { ticks }, { quiet }).catch((error: unknown) => {
    useSession.getState().setPlaying(false)
    if (quiet) notify(errorMessage(error), 'error')
  }).finally(() => { stepPending = false })
}

function useTransport(
  shortcutsLocked: boolean,
  onToggleMasthead: () => void,
  onTogglePalette: () => void,
  canTogglePalette: boolean,
) {
  const playing = useSession((state) => state.playing)
  const speed = useSession((state) => state.speed)
  useEffect(() => { void loadState() }, [])
  useEffect(() => {
    if (!playing) return
    const batchTicks = speed > 4 ? Math.max(1, Math.round(speed / 4)) : 1
    const intervalMs = Math.max(60, Math.round((1000 * batchTicks) / speed))
    const timer = window.setInterval(() => tick(batchTicks, true), intervalMs)
    return () => window.clearInterval(timer)
  }, [playing, speed])
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.defaultPrevented || event.repeat) return
      if (canTogglePalette && (event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'k') {
        event.preventDefault()
        onTogglePalette()
        return
      }
      if (shortcutsLocked) return
      if (event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey && event.key.toLowerCase() === 'h') {
        event.preventDefault()
        onToggleMasthead()
        return
      }
      if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return
      const target = event.target instanceof Element ? event.target : null
      if (target?.closest(ignoreShortcut)) return
      const state = useSession.getState()
      const tab = /^[1-9]$/.test(event.key) ? tabIds[Number(event.key) - 1] : undefined
      if (tab) {
        event.preventDefault()
        void selectWorkbench(tab)
      } else if (event.code === 'Space' && !target?.closest('button, a, [role="tab"], [role="switch"]')) {
        event.preventDefault()
        state.setPlaying(!state.playing)
      } else if (event.key === 'ArrowRight' && !target?.closest('[role="tablist"], canvas, [data-keyboard-scope]')) {
        event.preventDefault()
        tick(1)
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [shortcutsLocked, onToggleMasthead, onTogglePalette, canTogglePalette])
}

function HeaderControls({ tour, toggleTour, openSaves, openNarrator, openPalette }: {
  tour: boolean; toggleTour: () => void; openSaves: () => void; openNarrator: () => void; openPalette: () => void
}) {
  const snapshot = useSession((state) => state.snapshot)
  const busy = useSession((state) => state.busy)
  const playing = useSession((state) => state.playing)
  const speed = useSession((state) => state.speed)
  const theme = useSession((state) => state.theme)
  const narratorStreaming = useNarrator((state) => state.streaming)
  const narratorUnread = useNarrator((state) => state.unreadCount)
  const locked = !snapshot?.ledger.exact_conservation_ok
  const themeLabel = theme === 'daylight' ? '切换至 Obsidian' : '切换至 Archival Porcelain Daylight'
  const isPresetSpeed = PLAYBACK_SPEEDS.some((rate) => rate === speed)
  const [speedDraft, setSpeedDraft] = useState(() => (isPresetSpeed ? '' : formatSpeed(speed)))
  const [seedDraft, setSeedDraft] = useState(() => (snapshot ? String(snapshot.world_seed) : ''))
  useEffect(() => {
    setSpeedDraft(isPresetSpeed ? '' : formatSpeed(speed))
  }, [speed, isPresetSpeed])
  useEffect(() => {
    setSeedDraft(snapshot ? String(snapshot.world_seed) : '')
  }, [snapshot?.world_seed])

  const parsedSeed = parseWorldSeed(seedDraft)
  const seedDirty = snapshot !== null && seedDraft.trim() !== String(snapshot.world_seed)

  function commitSpeed() {
    const trimmed = speedDraft.trim()
    if (!trimmed) {
      setSpeedDraft(isPresetSpeed ? '' : formatSpeed(speed))
      return false
    }
    const parsed = normalizeSpeed(Number(trimmed))
    if (parsed === null) {
      notify(`请输入 ${MIN_SPEED}–${MAX_SPEED} 之间的有效倍速`, 'error')
      setSpeedDraft(isPresetSpeed ? '' : formatSpeed(speed))
      return false
    }
    useSession.getState().setSpeed(parsed)
    setSpeedDraft(PLAYBACK_SPEEDS.some((rate) => rate === parsed) ? '' : formatSpeed(parsed))
    return true
  }

  function commitSeed() {
    if (!snapshot || busy > 0) return
    if (parsedSeed === null) {
      notify('请输入非负整数作为世界种子', 'error')
      setSeedDraft(String(snapshot.world_seed))
      return
    }
    if (parsedSeed === snapshot.world_seed) {
      setSeedDraft(String(snapshot.world_seed))
      return
    }
    void resetWorld(parsedSeed).catch(() => {
      setSeedDraft(String(snapshot.world_seed))
    })
  }

  return <div className="header-controls" aria-label="模拟控制">
    <MagneticButton className="button button--primary playback-button" disabled={locked} aria-keyshortcuts="Space" aria-pressed={playing} title="播放或暂停 · Space" onClick={() => useSession.getState().setPlaying(!playing)}>
      {playing ? <Pause size={15} aria-hidden /> : <Play size={15} aria-hidden />} {playing ? '暂停' : '播放'}
    </MagneticButton>
    <div className="control-group speed-control" aria-label="播放速度" role="group">
      {PLAYBACK_SPEEDS.map((rate) => <Button key={rate} variant="ghost" aria-pressed={speed === rate} onClick={() => useSession.getState().setSpeed(rate)}>{rate}×</Button>)}
      <form
        className="control-inline-input control-speed-custom"
        data-active={!isPresetSpeed || undefined}
        onSubmit={(event) => {
          event.preventDefault()
          if (commitSpeed()) {
            const input = event.currentTarget.querySelector('input')
            input?.blur()
          }
        }}
      >
        <label className="sr-only" htmlFor="custom-speed">自定义播放倍数</label>
        <input
          id="custom-speed"
          type="text"
          inputMode="decimal"
          aria-label={`自定义播放倍数（${MIN_SPEED}–${MAX_SPEED}×）`}
          title={`自定义播放倍数（${MIN_SPEED}–${MAX_SPEED}×）· 回车应用`}
          placeholder="自定"
          value={speedDraft}
          onChange={(event) => setSpeedDraft(event.target.value)}
          onBlur={() => { void commitSpeed() }}
          onKeyDown={(event) => {
            if (event.key === 'Escape') {
              setSpeedDraft(isPresetSpeed ? '' : formatSpeed(speed))
              event.currentTarget.blur()
            }
          }}
        />
        <span className="control-unit" aria-hidden>×</span>
      </form>
    </div>
    <span className="control-divider" aria-hidden />
    <Button disabled={locked || busy > 0} aria-keyshortcuts="ArrowRight" title="向前推演一个月 · →" onClick={() => tick(1)}>+1 月</Button>
    <Button disabled={locked || busy > 0} onClick={() => tick(12)}>+12 月</Button>
    <form
      className="control-group seed-control"
      aria-label="世界种子"
      onSubmit={(event) => {
        event.preventDefault()
        commitSeed()
      }}
    >
      <label className="sr-only" htmlFor="world-seed">世界种子</label>
      <span className="control-prefix" aria-hidden>#</span>
      <input
        id="world-seed"
        type="text"
        inputMode="numeric"
        aria-label="自定义世界种子"
        title="输入任意非负整数并按回车或点击确认以重置世界"
        placeholder="种子"
        disabled={!snapshot || busy > 0}
        value={seedDraft}
        onChange={(event) => setSeedDraft(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === 'Escape') {
            setSeedDraft(snapshot ? String(snapshot.world_seed) : '')
            event.currentTarget.blur()
          }
        }}
      />
      {seedDirty && parsedSeed !== null && (
        <Button
          type="submit"
          variant="ghost"
          className="seed-action seed-apply"
          disabled={!snapshot || busy > 0}
          aria-label="应用自定义世界种子"
          title={`以种子 #${parsedSeed} 重置世界`}
        >
          <Check size={13} aria-hidden />
        </Button>
      )}
      <Button
        type="button"
        variant="ghost"
        className="seed-action"
        disabled={!snapshot || busy > 0}
        aria-label="随机世界种子"
        title="生成随机种子并重置世界"
        onClick={() => {
          if (!snapshot || busy > 0) return
          void resetWorld(randomWorldSeed(snapshot.world_seed)).catch(() => undefined)
        }}
      >
        <Dices size={14} aria-hidden />
      </Button>
    </form>
    <span className="control-divider" aria-hidden />
    <Button className="icon-button" variant="ghost" aria-label={themeLabel} title={themeLabel} onClick={() => {
      const state = useSession.getState()
      state.setTheme(state.theme === 'daylight' ? 'obsidian' : 'daylight')
    }}>
      {theme === 'daylight' ? <Sun size={17} aria-hidden /> : <Moon size={17} aria-hidden />}
    </Button>
    <Button variant="ghost" className="command-trigger" aria-keyshortcuts="Control+K Meta+K" title="全局指令台 · Ctrl+K" onClick={openPalette}>
      <Search size={14} aria-hidden /> <kbd>Ctrl K</kbd>
    </Button>
    <Button variant="ghost" title="世界存档与时间回溯" onClick={openSaves}>
      <History size={15} aria-hidden /> 存档回溯
    </Button>
    <Button variant="ghost" title="市场变化自然语言归因讲述" onClick={openNarrator}>
      <Newspaper size={15} aria-hidden /> 市场归因
      {narratorStreaming ? (
        <span className="narrator-nav-badge" aria-label="归因生成中">…</span>
      ) : narratorUnread > 0 ? (
        <span className="narrator-nav-badge" aria-label={`${narratorUnread} 条未读归因`}>{narratorUnread}</span>
      ) : null}
    </Button>
    <Button data-mode-toggle aria-expanded={tour} onClick={toggleTour}>
      {tour ? <LayoutTemplate size={15} aria-hidden /> : <BookOpen size={15} aria-hidden />} {tour ? '工作台模式' : '导览模式'}
    </Button>
  </div>
}

function WorldStatus() {
  const snapshot = useSession((state) => state.snapshot)
  const busy = useSession((state) => state.busy)
  const playing = useSession((state) => state.playing)
  const connectionError = useSession((state) => state.connectionError)
  if (!snapshot) return null
  const school = snapshot.economic_schools?.find(option => option.id === snapshot.active_economic_school)
  const schoolLabel = school?.label_zh ?? '自定义经济闭合'
  const conserved = snapshot.ledger.exact_conservation_ok && snapshot.ledger.net_financial_assets_raw === '0'
  return <div className="session-status" aria-label="世界状态">
    <Badge className="status-connection" tone={connectionError ? 'negative' : playing ? 'positive' : busy ? 'neutral' : 'positive'}>
      <span className="status-dot" />{connectionError ? '连接中断' : playing ? '播放中' : busy ? '执行中' : '已连接'}
    </Badge>
    <Badge className="status-time"><Activity size={13} aria-hidden /> T{snapshot.tick}</Badge>
    <Badge tone="accent" className="status-model" title={schoolLabel}><Atom size={13} aria-hidden /> <span>{schoolLabel}</span></Badge>
    <Badge tone={conserved ? 'positive' : 'negative'} className="mono" title="Rust 固定点净金融资产余额">
      <ShieldCheck size={13} aria-hidden />{conserved ? 'SFC ≡ 0_i128' : `SFC Δ ${snapshot.ledger.net_financial_assets_raw}_i128`}
    </Badge>
  </div>
}

class WorkbenchBoundary extends Component<{ children: ReactNode }, { error: string | null }> {
  state = { error: null } as { error: string | null }
  static getDerivedStateFromError(error: unknown) {
    return { error: error instanceof Error ? error.message : String(error) }
  }
  render() {
    return this.state.error ? <Banner>工作台无法加载。{this.state.error} <Button variant="ghost" onClick={() => window.location.reload()}>重载界面</Button></Banner> : this.props.children
  }
}

function Notifications({ arena }: { arena: boolean }) {
  const toasts = useSession((state) => state.toasts)
  const dismiss = useSession((state) => state.dismissToast)
  return <Toast.Provider duration={4800}>
    {toasts.map((toast) => <Toast.Root className="toast" key={toast.id} data-tone={toast.tone} open duration={toast.tone === 'error' ? 9000 : 4800} onOpenChange={(open) => { if (!open) dismiss(toast.id) }}>
      <Toast.Description className="toast-content">{toast.message}</Toast.Description>
      <Toast.Close asChild><Button variant="ghost" aria-label="关闭通知"><X size={15} aria-hidden /></Button></Toast.Close>
    </Toast.Root>)}
    <Toast.Viewport className="toast-viewport" data-arena={arena || undefined} label="通知（{hotkey}）" />
  </Toast.Provider>
}

function WorkbenchTabs({ tab }: { tab: Workbench }) {
  const list = useRef<HTMLDivElement>(null)
  const [pointer, setPointer] = useState<Workbench>()
  const [focus, setFocus] = useState<Workbench>()
  const preview = pointer ?? focus

  useLayoutEffect(() => {
    const element = list.current
    const selected =
      element?.querySelector<HTMLButtonElement>(`[data-workbench="${tab}"]`) ??
      element?.querySelector<HTMLButtonElement>('[data-state="active"]')
    if (!element || !selected) return
    setFocus(undefined)
    const activeEl = document.activeElement
    if (activeEl instanceof HTMLElement && element.contains(activeEl) && activeEl !== selected) {
      if (activeEl.matches(':focus-visible')) {
        selected.focus({ preventScroll: true })
      } else {
        activeEl.blur()
      }
    }
    function positionGauge() {
      if (!element || !selected) return
      element.style.setProperty('--gauge-x', `${selected.offsetLeft}px`)
      element.style.setProperty('--gauge-width', `${selected.offsetWidth}px`)
    }
    positionGauge()
    const scroller = element.parentElement
    if (scroller && element.offsetWidth > scroller.clientWidth) {
      const left = selected.offsetLeft
      const right = left + selected.offsetWidth
      if (left < scroller.scrollLeft || right > scroller.scrollLeft + scroller.clientWidth) {
        scroller.scrollTo({
          left: left - (scroller.clientWidth - selected.offsetWidth) / 2,
          behavior: window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth',
        })
      }
    }
    const observer = new ResizeObserver(positionGauge)
    observer.observe(element)
    for (const button of element.querySelectorAll('button')) observer.observe(button)
    return () => observer.disconnect()
  }, [tab])

  useLayoutEffect(() => {
    const element = list.current
    if (!element || !preview) return
    const trigger = element.querySelector<HTMLButtonElement>(`[data-workbench="${preview}"]`)
    if (!trigger) return
    const place = () => {
      element.style.setProperty('--preview-x', `${trigger.offsetLeft}px`)
      element.style.setProperty('--preview-width', `${trigger.offsetWidth}px`)
    }
    place()
    const resize = new ResizeObserver(place)
    resize.observe(element)
    resize.observe(trigger)
    return () => resize.disconnect()
  }, [preview])

  return <div className="workbench-nav" onPointerLeave={() => setPointer(undefined)}>
    <div className="nav-scroll">
      <Tabs.List ref={list} className="workbench-tabs" aria-label="工作台" data-preview={(preview !== undefined && preview !== tab) || undefined}
        onBlur={event => { if (!event.currentTarget.contains(event.relatedTarget)) setFocus(undefined) }}>
        <span className="workbench-gauge" aria-hidden />
        <span className="workbench-preview-gauge" aria-hidden />
        {tabIds.map((id, index) => {
          const workbench = workbenches[id]
          const prepare = () => { void workbench.view.preload().catch(() => undefined) }
          return <Tabs.Trigger key={id} className="workbench-tab" value={id} data-workbench={id} aria-label={workbench.title}
            aria-keyshortcuts={String(index + 1)} onPointerEnter={event => {
              if (event.pointerType === 'mouse' || event.pointerType === 'pen') setPointer(id)
              prepare()
            }} onFocus={event => {
              if (event.currentTarget.matches(':focus-visible') && id !== tab) setFocus(id)
              prepare()
            }}>
            <span className="workbench-tab-label"><kbd aria-hidden>{index + 1}</kbd>{workbench.tab}</span>
          </Tabs.Trigger>
        })}
      </Tabs.List>
    </div>
    {preview && preview !== tab && <div className="workbench-nav-preview" aria-hidden="true">{workbenches[preview].description}</div>}
  </div>
}

function WorkbenchLoading({ title }: { title: string }) {
  return <div className="workbench-loading"><StageLoader active title={title} /></div>
}

export default function App() {
  const [splashOpen, setSplashOpen] = useState(shouldShowSplash)
  const [tour, setTour] = useState(false)
  const heading = useRef<HTMLHeadingElement>(null)
  const tourHeading = useRef<HTMLHeadingElement>(null)
  const stage = useRef<HTMLDivElement>(null)
  const progressBar = useRef<HTMLDivElement>(null)
  const mastheadControls = useRef<HTMLDivElement>(null)
  const scrollCheckpoint = useRef(0)
  const lastScrollTop = useRef(0)
  const foldHeightRef = useRef(68)
  const toolbarSettlingUntil = useRef(0)
  const lastStageMetricsRef = useRef({ scrollHeight: 0, clientHeight: 0 })
  const [mastheadCollapsed, setMastheadCollapsed] = useState(false)
  const mastheadCollapsedRef = useRef(false)
  const manualCollapseRef = useRef(false)
  const focusMode = useRef(false)
  const [savesOpen, setSavesOpen] = useState(false)
  const [narratorOpen, setNarratorOpen] = useState(false)
  const [paletteOpen, setPaletteOpen] = useState(false)

  const changeMasthead = useCallback((collapse: boolean, manual = false) => {
    if (!collapse || mastheadCollapsedRef.current === false) {
      const measured = mastheadControls.current?.offsetHeight
      if (measured && measured > 20) foldHeightRef.current = measured
    }
    toolbarSettlingUntil.current = Math.max(toolbarSettlingUntil.current, performance.now() + 340)
    const currentTop = stage.current?.scrollTop ?? 0
    scrollCheckpoint.current = currentTop
    headingCheckpoint.current = currentTop
    lastScrollTop.current = currentTop
    mastheadCollapsedRef.current = collapse
    manualCollapseRef.current = manual && collapse
    setMastheadCollapsed(collapse)
  }, [])

  const toggleMasthead = useCallback(() => {
    changeMasthead(!mastheadCollapsedRef.current, true)
  }, [changeMasthead])

  const closeSplash = useCallback(() => {
    setSplashOpen(false)
    requestAnimationFrame(() => heading.current?.focus({ preventScroll: true }))
  }, [])
  const openTour = useCallback(() => {
    navigationTransition?.skipTransition()
    navigationVersion++
    focusMode.current = true
    setTour(true)
  }, [])
  const closeTour = useCallback((target?: Workbench) => {
    focusMode.current = true
    setTour(false)
    if (location.hash.startsWith('#tour-')) history.replaceState(null, '', location.pathname + location.search)
    if (target) void selectWorkbench(target)
  }, [])

  const togglePalette = useCallback(() => {
    setPaletteOpen((prev) => !prev)
  }, [])

  useTransport(splashOpen || tour || savesOpen || narratorOpen || paletteOpen, toggleMasthead, togglePalette, !splashOpen && !tour)

  const tab = useSession((state) => state.tab)
  const snapshot = useSession((state) => state.snapshot)
  useEffect(() => {
    useNarrator.getState().setDrawerOpen(narratorOpen)
  }, [narratorOpen])
  useEffect(() => {
    useNarrator.getState().observeSnapshot(snapshot, narratorOpen)
  }, [snapshot, narratorOpen])
  const loading = useSession((state) => state.loading)
  const connectionError = useSession((state) => state.connectionError)
  const [visited, setVisited] = useState<ReadonlySet<Workbench>>(() => new Set(['cockpit']))
  const headingBoxRef = useRef<HTMLDivElement>(null)
  const [headingCollapsed, setHeadingCollapsed] = useState(() => defaultHeadingCollapsed(tab))
  const headingCollapsedRef = useRef(headingCollapsed)
  const headingManualRef = useRef(false)
  const headingFoldHeightRef = useRef(76)
  const headingCheckpoint = useRef(0)
  const touchStartYRef = useRef<number | null>(null)
  const current = workbenches[tab]

  const changeHeading = useCallback((collapse: boolean, manual = false) => {
    if (collapse && !headingCollapsedRef.current) {
      const measured = headingBoxRef.current?.offsetHeight
      if (measured && measured > 48) {
        headingFoldHeightRef.current = Math.max(40, measured - 44)
      }
    }
    toolbarSettlingUntil.current = Math.max(toolbarSettlingUntil.current, performance.now() + 360)
    const currentTop = stage.current?.scrollTop ?? 0
    scrollCheckpoint.current = currentTop
    headingCheckpoint.current = currentTop
    lastScrollTop.current = currentTop
    headingCollapsedRef.current = collapse
    headingManualRef.current = manual && collapse
    setHeadingCollapsed(collapse)
  }, [])

  useEffect(() => {
    setVisited((previous) => previous.has(tab) ? previous : new Set([...previous, tab]))
  }, [tab])

  useLayoutEffect(() => {
    if (stage.current) stage.current.scrollTop = 0
    if (progressBar.current) progressBar.current.style.setProperty('--scroll-p', '0')
    scrollCheckpoint.current = 0
    headingCheckpoint.current = 0
    lastScrollTop.current = 0
    toolbarSettlingUntil.current = 0
    lastStageMetricsRef.current = {
      scrollHeight: stage.current?.scrollHeight ?? 0,
      clientHeight: stage.current?.clientHeight ?? 0,
    }
    mastheadCollapsedRef.current = false
    manualCollapseRef.current = false
    setMastheadCollapsed(false)
    const initialHeadingCollapsed = defaultHeadingCollapsed(tab)
    headingCollapsedRef.current = initialHeadingCollapsed
    headingManualRef.current = false
    setHeadingCollapsed(initialHeadingCollapsed)
  }, [tab, tour])

  useEffect(() => {
    const element = stage.current
    if (!element || tour) return

    function onWheel(event: WheelEvent) {
      if (performance.now() < toolbarSettlingUntil.current) return
      if (element!.scrollTop <= 4 && event.deltaY < -8) {
        if (headingCollapsedRef.current) changeHeading(false)
        if (mastheadCollapsedRef.current) changeMasthead(false)
      }
    }

    function onTouchStart(event: TouchEvent) {
      touchStartYRef.current = element!.scrollTop <= 4 ? (event.touches[0]?.clientY ?? null) : null
    }

    function onTouchMove(event: TouchEvent) {
      if (touchStartYRef.current === null || performance.now() < toolbarSettlingUntil.current) return
      const currentY = event.touches[0]?.clientY ?? touchStartYRef.current
      const pullDown = currentY - touchStartYRef.current
      if (element!.scrollTop <= 4 && pullDown > 28) {
        if (headingCollapsedRef.current) changeHeading(false)
        if (mastheadCollapsedRef.current) changeMasthead(false)
        touchStartYRef.current = null
      }
    }

    function clearTouch() {
      touchStartYRef.current = null
    }

    element.addEventListener('wheel', onWheel, { passive: true })
    element.addEventListener('touchstart', onTouchStart, { passive: true })
    element.addEventListener('touchmove', onTouchMove, { passive: true })
    element.addEventListener('touchend', clearTouch, { passive: true })
    element.addEventListener('touchcancel', clearTouch, { passive: true })
    return () => {
      element.removeEventListener('wheel', onWheel)
      element.removeEventListener('touchstart', onTouchStart)
      element.removeEventListener('touchmove', onTouchMove)
      element.removeEventListener('touchend', clearTouch)
      element.removeEventListener('touchcancel', clearTouch)
    }
  }, [changeHeading, changeMasthead, tour])

  function trackStageScroll(element: HTMLDivElement) {
    const top = element.scrollTop
    const maxScroll = element.scrollHeight - element.clientHeight
    if (progressBar.current) {
      const ratio = maxScroll > 8 ? Math.min(1, Math.max(0, top / maxScroll)) : 0
      progressBar.current.style.setProperty('--scroll-p', ratio.toFixed(4))
    }
    const prevMetrics = lastStageMetricsRef.current
    if (element.scrollHeight !== prevMetrics.scrollHeight || element.clientHeight !== prevMetrics.clientHeight) {
      lastStageMetricsRef.current = { scrollHeight: element.scrollHeight, clientHeight: element.clientHeight }
      scrollCheckpoint.current = top
      headingCheckpoint.current = top
      lastScrollTop.current = top
      return
    }
    const now = performance.now()
    if (now < toolbarSettlingUntil.current) {
      scrollCheckpoint.current = top
      headingCheckpoint.current = top
      lastScrollTop.current = top
      return
    }
    const previousTop = lastScrollTop.current
    const stepDelta = top - previousTop
    lastScrollTop.current = top

    if (top <= 6) {
      scrollCheckpoint.current = 0
      headingCheckpoint.current = 0
      if (mastheadCollapsedRef.current && (!manualCollapseRef.current || previousTop > 8)) {
        changeMasthead(false)
      }
      if (headingCollapsedRef.current && previousTop > 6 && stepDelta < 0) {
        changeHeading(false)
      }
      return
    }

    if (stepDelta < 0) {
      headingCheckpoint.current = top
      if (mastheadCollapsedRef.current && scrollCheckpoint.current - top >= 28) {
        changeMasthead(false)
      }
      return
    }

    if (stepDelta > 0) {
      if (mastheadCollapsedRef.current) {
        scrollCheckpoint.current = top
        manualCollapseRef.current = false
      }
      if (
        !headingCollapsedRef.current &&
        maxScroll > headingFoldHeightRef.current + 36 &&
        top >= 24 &&
        top - headingCheckpoint.current >= 16
      ) {
        changeHeading(true)
      }
      const foldHeight = mastheadControls.current?.offsetHeight || foldHeightRef.current
      if (
        !mastheadCollapsedRef.current &&
        maxScroll > foldHeight + 72 &&
        top >= 76 &&
        top - scrollCheckpoint.current >= 44 &&
        !mastheadControls.current?.contains(document.activeElement)
      ) {
        changeMasthead(true)
      }
    }
  }

  useEffect(() => {
    if (!tour && focusMode.current) {
      focusMode.current = false
      heading.current?.focus({ preventScroll: true })
    }
  }, [tour])

  useEffect(() => {
    if (!tour) return
    const onEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !event.defaultPrevented) closeTour()
    }
    window.addEventListener('keydown', onEscape)
    return () => window.removeEventListener('keydown', onEscape)
  }, [closeTour, tour])

  return <>
    {splashOpen && <Splash onEnter={closeSplash} />}
    <div className="instrument-shell" inert={splashOpen}>
      <WorkbenchNavigation value={selectWorkbench}>
        <Tabs.Root className="instrument-layout" value={tab} activationMode="manual" onValueChange={(value) => void selectWorkbench(value as Workbench)}>
          <header className="masthead" data-collapsed={mastheadCollapsed && !tour}>
            <div
              id="masthead-controls"
              ref={mastheadControls}
              className="masthead-fold"
              inert={mastheadCollapsed && !tour}
              onTransitionEnd={(event) => {
                if (event.target === mastheadControls.current && event.propertyName === 'grid-template-rows') {
                  const top = stage.current?.scrollTop ?? 0
                  lastStageMetricsRef.current = {
                    scrollHeight: stage.current?.scrollHeight ?? 0,
                    clientHeight: stage.current?.clientHeight ?? 0,
                  }
                  scrollCheckpoint.current = top
                  lastScrollTop.current = top
                  toolbarSettlingUntil.current = Math.max(toolbarSettlingUntil.current, performance.now() + 64)
                }
              }}
            >
              <div className="masthead-clip"><div className="shell masthead-inner">
                <div className="brand"><InstrumentMark /><div><span className="brand-name">SocioSim</span><small>社会经济模拟引擎</small></div></div>
                <HeaderControls tour={tour} toggleTour={tour ? () => closeTour() : openTour} openSaves={() => setSavesOpen(true)} openNarrator={() => setNarratorOpen(true)} openPalette={() => setPaletteOpen(true)} />
              </div></div>
            </div>
            {!tour && <div className="nav-shell"><div className="shell nav-inner">
              <WorkbenchTabs tab={tab} />
              <div className="nav-right-cluster">
                <WorldStatus />
                <Button
                  variant="ghost"
                  className="masthead-toggle"
                  aria-controls="masthead-controls"
                  aria-expanded={!mastheadCollapsed}
                  aria-keyshortcuts="Alt+H"
                  title="收起或展开顶栏 · Alt+H"
                  onClick={toggleMasthead}
                >
                  {mastheadCollapsed ? <><ChevronDown size={14} aria-hidden /> 展开顶栏</> : <><ChevronUp size={14} aria-hidden /> 收起顶栏</>}
                </Button>
              </div>
            </div></div>}
          </header>
          <Notifications arena={tab === 'arena'} />
          <SaveDrawer open={savesOpen} onClose={() => setSavesOpen(false)} />
          <NarratorDrawer
            open={narratorOpen}
            onClose={() => setNarratorOpen(false)}
            onOpenProviders={() => {
              setNarratorOpen(false)
              void selectWorkbench('arena')
            }}
          />
          <CommandPalette
            open={paletteOpen}
            onClose={() => setPaletteOpen(false)}
            onSelectWorkbench={(targetTab, focusId) => void selectWorkbench(targetTab, focusId)}
            onOpenSaves={() => setSavesOpen(true)}
            onToggleMasthead={toggleMasthead}
            onToggleHeading={() => changeHeading(!headingCollapsedRef.current, true)}
            onStep={(ticks) => tick(ticks)}
          />
          {tour && <Suspense fallback={<Empty>正在打开导览…</Empty>}><Tour onExit={closeTour} heading={tourHeading} /></Suspense>}
          <main className="shell workspace" hidden={tour}>
            <WorkbenchHeading
              workbench={tab}
              title={current.title}
              description={current.description}
              heading={heading}
              containerRef={headingBoxRef}
              collapsed={headingCollapsed}
              onToggle={() => changeHeading(!headingCollapsedRef.current, true)}
              onTransitionEnd={(event) => {
                if (
                  (event.target === headingBoxRef.current && event.propertyName === 'padding-bottom') ||
                  (event.propertyName === 'grid-template-rows' && event.target instanceof Node && headingBoxRef.current?.contains(event.target))
                ) {
                  const top = stage.current?.scrollTop ?? 0
                  lastStageMetricsRef.current = {
                    scrollHeight: stage.current?.scrollHeight ?? 0,
                    clientHeight: stage.current?.clientHeight ?? 0,
                  }
                  scrollCheckpoint.current = top
                  headingCheckpoint.current = top
                  lastScrollTop.current = top
                  toolbarSettlingUntil.current = Math.max(toolbarSettlingUntil.current, performance.now() + 64)
                }
              }}
            />
            {connectionError && <div className="connection-banner"><Banner>{connectionError} <Button variant="ghost" disabled={loading} onClick={() => void loadState()}>重新连接</Button></Banner></div>}
            <div className="stage-progress-track" aria-hidden="true"><div ref={progressBar} className="stage-progress-fill" /></div>
          <div className="workbench-stage" ref={stage} aria-label="工作台内容" onScroll={event => trackStageScroll(event.currentTarget)}>
              {tabIds.map((id) => {
                const isActive = id === tab
                const { View } = workbenches[id].view
                const keepMounted = id === 'cockpit' || id === 'terminal' || id === 'arena'
                if (!isActive && (!keepMounted || !visited.has(id))) return null
                return <Tabs.Content key={id} className="workbench-content" value={id} forceMount={keepMounted ? true : undefined} hidden={!isActive}>
                  {snapshot ? <WorkbenchBoundary><Suspense fallback={<WorkbenchLoading title="正在加载工作台" />}><View /></Suspense></WorkbenchBoundary>
                    : connectionError ? <Empty>等待服务重新连接</Empty> : <WorkbenchLoading title="正在读取世界快照" />}
                </Tabs.Content>
              })}
            </div>
          </main>
        </Tabs.Root>
      </WorkbenchNavigation>
    </div>
  </>
}
