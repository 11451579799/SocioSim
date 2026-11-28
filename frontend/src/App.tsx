import * as Tabs from '@radix-ui/react-tabs'
import * as Toast from '@radix-ui/react-toast'
import { Activity, Atom, BookOpen, History, LayoutTemplate, Moon, Pause, Play, ShieldCheck, Sun, X } from 'lucide-react'
import { Component, lazy, Suspense, use, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { ComponentType, ReactNode } from 'react'
import { flushSync } from 'react-dom'
import { Badge, Banner, Button, Empty } from './components/ui'
import { WorkbenchHeading } from './components/HeroSpecimen'
import { SaveDrawer } from './components/SaveDrawer'
import { InstrumentMark, Splash, shouldShowSplash } from './components/Splash'
import { resolvePhysicsPreset } from './lib/physics-presets'
import { errorMessage, loadState, mutate, notify, resetWorld, useSession, WORLD_SEEDS } from './lib/store'
import type { Workbench } from './lib/store'
import { WorkbenchNavigation } from './lib/workbench-navigation'
import { presetNames } from './views/ChaosConfig'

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
  contagion: { title: 'Contagion / 中观传染', tab: '中观传染', description: '对比供应冲击下的信用政策，逐步追查逾期发票与银行减值的来源。', view: deferredView(() => import('./views/Contagion')) },
} satisfies Record<Workbench, { title: string; tab: string; description: string; view: ReturnType<typeof deferredView> }>

const tabIds = Object.keys(workbenches) as Workbench[]
const playbackSpeeds = [1, 2, 4] as const
const ignoreShortcut = 'input, textarea, select, [contenteditable]:not([contenteditable="false"]), [role="slider"]'

let navigationVersion = 0
let navigationTransition: ViewTransition | undefined

async function selectWorkbench(tab: Workbench) {
  const version = ++navigationVersion
  navigationTransition?.skipTransition()
  if (tab === useSession.getState().tab) return
  await workbenches[tab].view.preload().catch(() => undefined)
  if (navigationVersion !== version) return

  const state = useSession.getState()
  if (!document.startViewTransition || document.hidden || window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
    state.setTab(tab)
    return
  }
  const transition = document.startViewTransition(() => {
    if (navigationVersion === version) flushSync(() => useSession.getState().setTab(tab))
  })
  navigationTransition = transition
  void transition.ready.catch(() => undefined)
  void transition.finished.catch(() => undefined).finally(() => {
    if (navigationTransition === transition) navigationTransition = undefined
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

function useTransport(shortcutsLocked: boolean) {
  const playing = useSession((state) => state.playing)
  const speed = useSession((state) => state.speed)
  useEffect(() => { void loadState() }, [])
  useEffect(() => {
    if (!playing) return
    const timer = window.setInterval(() => tick(1, true), 1000 / speed)
    return () => window.clearInterval(timer)
  }, [playing, speed])
  useEffect(() => {
    if (shortcutsLocked) return
    function onKeyDown(event: KeyboardEvent) {
      if (event.defaultPrevented || event.repeat || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return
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
  }, [shortcutsLocked])
}

function HeaderControls({ tour, toggleTour, openSaves }: { tour: boolean; toggleTour: () => void; openSaves: () => void }) {
  const snapshot = useSession((state) => state.snapshot)
  const busy = useSession((state) => state.busy)
  const playing = useSession((state) => state.playing)
  const speed = useSession((state) => state.speed)
  const theme = useSession((state) => state.theme)
  const locked = !snapshot?.ledger.exact_conservation_ok
  const themeLabel = theme === 'daylight' ? '切换至 Obsidian' : '切换至 Archival Porcelain Daylight'
  return <div className="header-controls" aria-label="模拟控制">
    <Button className="playback-button" variant="primary" disabled={locked} aria-keyshortcuts="Space" aria-pressed={playing} title="播放或暂停 · Space" onClick={() => useSession.getState().setPlaying(!playing)}>
      {playing ? <Pause size={15} aria-hidden /> : <Play size={15} aria-hidden />} {playing ? '暂停' : '播放'}
    </Button>
    <div className="control-group" aria-label="播放速度" role="group">
      {playbackSpeeds.map((rate) => <Button key={rate} variant="ghost" aria-pressed={speed === rate} onClick={() => useSession.getState().setSpeed(rate)}>{rate}×</Button>)}
    </div>
    <span className="control-divider" aria-hidden />
    <Button disabled={locked || busy > 0} aria-keyshortcuts="ArrowRight" title="向前推演一个月 · →" onClick={() => tick(1)}>+1 月</Button>
    <Button disabled={locked || busy > 0} onClick={() => tick(12)}>+12 月</Button>
    <label className="sr-only" htmlFor="world-seed">世界种子</label>
    <select id="world-seed" value={snapshot?.world_seed ?? ''} disabled={!snapshot || busy > 0} onChange={(event) => void resetWorld(Number(event.target.value)).catch(() => undefined)}>
      {!snapshot && <option value="">世界种子</option>}
      {snapshot && !WORLD_SEEDS.some((seed) => seed === snapshot.world_seed) && <option value={snapshot.world_seed}>#{snapshot.world_seed}</option>}
      {WORLD_SEEDS.map((seed) => <option value={seed} key={seed}>#{seed}</option>)}
    </select>
    <Button className="icon-button" variant="ghost" aria-label={themeLabel} title={themeLabel} onClick={() => {
      const state = useSession.getState()
      state.setTheme(state.theme === 'daylight' ? 'obsidian' : 'daylight')
    }}>
      {theme === 'daylight' ? <Sun size={18} aria-hidden /> : <Moon size={18} aria-hidden />}
    </Button>
    <Button variant="ghost" title="世界存档与时间回溯" onClick={openSaves}>
      <History size={15} aria-hidden /> 存档回溯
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
  const preset = resolvePhysicsPreset(snapshot.world_physics, snapshot.physics_presets)
  const presetLabel = preset === 'custom' ? '自定义' : presetNames[preset]
  const conserved = snapshot.ledger.exact_conservation_ok && snapshot.ledger.net_financial_assets_raw === '0'
  return <div className="session-status" aria-label="世界状态">
    <Badge tone={connectionError ? 'negative' : playing ? 'positive' : busy ? 'neutral' : 'positive'}><span className="status-dot" />{connectionError ? '连接中断' : playing ? '播放中' : busy ? '执行中' : '已连接'}</Badge>
    <Badge className="status-time"><Activity size={13} aria-hidden /> T{snapshot.tick}</Badge>
    <Badge tone="accent"><Atom size={13} aria-hidden /> WorldPhysics · {presetLabel}</Badge>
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

  useLayoutEffect(() => {
    const element = list.current
    const selected = element?.querySelector<HTMLButtonElement>('[data-state="active"]')
    if (!element || !selected) return
    function positionGauge() {
      if (!element || !selected) return
      element.style.setProperty('--gauge-x', selected.offsetLeft + 'px')
      element.style.setProperty('--gauge-width', selected.offsetWidth + 'px')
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

  return <div className="nav-scroll">
    <Tabs.List ref={list} className="workbench-tabs" aria-label="工作台">
      <span className="workbench-gauge" aria-hidden />
      {tabIds.map((id, index) => {
        const workbench = workbenches[id]
        const prepare = () => { void workbench.view.preload().catch(() => undefined) }
        return <Tabs.Trigger key={id} className="workbench-tab" value={id} aria-label={workbench.title}
          aria-keyshortcuts={String(index + 1)} onPointerEnter={prepare} onFocus={prepare}>
          <span className="workbench-tab-label"><kbd aria-hidden>{index + 1}</kbd>{workbench.tab}</span>
        </Tabs.Trigger>
      })}
    </Tabs.List>
  </div>
}

export default function App() {
  const [splashOpen, setSplashOpen] = useState(shouldShowSplash)
  const [tour, setTour] = useState(false)
  const heading = useRef<HTMLHeadingElement>(null)
  const tourHeading = useRef<HTMLHeadingElement>(null)
  const stage = useRef<HTMLDivElement>(null)
  const focusMode = useRef(false)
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
  useTransport(splashOpen || tour)
  const tab = useSession((state) => state.tab)
  const snapshot = useSession((state) => state.snapshot)
  const loading = useSession((state) => state.loading)
  const connectionError = useSession((state) => state.connectionError)
  const [visited, setVisited] = useState<ReadonlySet<Workbench>>(() => new Set(['cockpit']))
  const [savesOpen, setSavesOpen] = useState(false)
  const [headingCollapsed, setHeadingCollapsed] = useState(false)
  const current = workbenches[tab]

  useEffect(() => {
    setVisited((previous) => previous.has(tab) ? previous : new Set([...previous, tab]))
    setHeadingCollapsed(tab === 'spatial' || tab === 'chaos' || tab === 'contagion')
  }, [tab])
  useLayoutEffect(() => {
    if (stage.current) stage.current.scrollTop = 0
  }, [tab, tour])
  useEffect(() => {
    const el = stage.current
    if (!el) return
    const onScroll = () => {
      if (el.scrollTop > 32) setHeadingCollapsed(true)
    }
    el.addEventListener('scroll', onScroll, { passive: true })
    return () => el.removeEventListener('scroll', onScroll)
  }, [])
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
        <header className="masthead">
          <div className="shell masthead-inner">
            <div className="brand"><InstrumentMark /><div><span className="brand-name">SocioSim</span><small>社会经济模拟引擎</small></div></div>
            <HeaderControls tour={tour} toggleTour={tour ? () => closeTour() : openTour} openSaves={() => setSavesOpen(true)} />
          </div>
          {!tour && <div className="nav-shell"><div className="shell nav-inner"><WorkbenchTabs tab={tab} /><WorldStatus /></div></div>}
        </header>
        <Notifications arena={tab === 'arena'} />
        <SaveDrawer open={savesOpen} onClose={() => setSavesOpen(false)} />
        {tour && <Suspense fallback={<Empty>正在打开导览…</Empty>}><Tour onExit={closeTour} heading={tourHeading} /></Suspense>}
        <main className="shell workspace" hidden={tour}>
          <WorkbenchHeading
            title={current.title}
            description={current.description}
            heading={heading}
            collapsed={headingCollapsed}
            onToggle={() => setHeadingCollapsed((prev) => !prev)}
          />
          {connectionError && <div className="connection-banner"><Banner>{connectionError} <Button variant="ghost" disabled={loading} onClick={() => void loadState()}>重新连接</Button></Banner></div>}
          <div className="workbench-stage" ref={stage} aria-label="工作台内容">
            {tabIds.map((id) => {
              const isActive = id === tab
              const { View } = workbenches[id].view
              const keepMounted = id === 'cockpit' || id === 'terminal' || id === 'arena'
              if (!isActive && (!keepMounted || !visited.has(id))) return null
              return <Tabs.Content key={id} className="workbench-content" value={id} forceMount={keepMounted ? true : undefined} hidden={!isActive}>
                {snapshot ? <WorkbenchBoundary><Suspense fallback={<Empty>正在加载工作台…</Empty>}><View /></Suspense></WorkbenchBoundary> : <Empty>{connectionError ? '等待服务重新连接' : '正在读取世界快照…'}</Empty>}
              </Tabs.Content>
            })}
          </div>
        </main>
      </Tabs.Root>
      </WorkbenchNavigation>
    </div>
  </>
}
