import * as Tabs from '@radix-ui/react-tabs'
import * as Toast from '@radix-ui/react-toast'
import { AnimatePresence, LayoutGroup, motion, MotionConfig } from 'motion/react'
import {
  BookOpen,
  CandlestickChart,
  Check,
  Compass,
  Dices,
  History,
  LayoutDashboard,
  LayoutTemplate,
  Moon,
  Network,
  Newspaper,
  Orbit,
  PanelLeftClose,
  PanelLeftOpen,
  Pause,
  Play,
  Search,
  ShieldAlert,
  ShieldCheck,
  Sun,
  Swords,
  X,
} from 'lucide-react'
import { Component, lazy, Suspense, use, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { ComponentType, PointerEvent as ReactPointerEvent, ReactNode } from 'react'
import { flushSync } from 'react-dom'
import { CommandPalette } from './components/CommandPalette'
import { NarratorDrawer } from './components/NarratorDrawer'
import { SaveDrawer } from './components/SaveDrawer'
import { ScenarioDropOverlay } from './components/ScenarioDropOverlay'
import { SocioSimLogo } from './components/SocioSimLogo'
import { Splash, shouldShowSplash } from './components/Splash'
import StageLoader from './components/StageLoader'
import { Banner, Button, Empty } from './components/ui'
import { WorkbenchTelemetry } from './components/WorkbenchHeading'
import { EASE_FLUID, SPRING_FLUID, SPRING_SNAPPY } from './lib/morph'
import { useNarrator } from './lib/narrator'
import {
  errorMessage,
  formatSpeed,
  loadState,
  MAX_SPEED,
  MIN_SPEED,
  mutate,
  normalizeSpeed,
  notify,
  parseWorldSeed,
  PLAYBACK_SPEEDS,
  randomWorldSeed,
  resetWorld,
  useSession,
} from './lib/store'
import type { Workbench } from './lib/store'
import { WorkbenchNavigation } from './lib/workbench-navigation'

const Tour = lazy(() => import('./components/Tour'))

const SIDEBAR_STORAGE_KEY = 'sociosim-sidebar-width'
const SIDEBAR_DEFAULT = 216
const SIDEBAR_MIN = 168
const SIDEBAR_MAX = 336
const SIDEBAR_ICON_WIDTH = 56
const SIDEBAR_SNAP_COLLAPSE = 112

type SidebarMode = 'expanded' | 'compact' | 'hidden'

function readSavedSidebarWidth(): number {
  try {
    const raw = Number(localStorage.getItem(SIDEBAR_STORAGE_KEY))
    if (Number.isFinite(raw) && raw >= SIDEBAR_MIN && raw <= SIDEBAR_MAX) return Math.round(raw)
  } catch { /* ignore */ }
  return SIDEBAR_DEFAULT
}

function deferredView(load: () => Promise<{ default: ComponentType }>) {
  let request: ReturnType<typeof load> | undefined
  let ready: ComponentType | undefined
  const preload = () => (request ??= load().then((module) => { ready = module.default; return module }))
  function View() {
    const WorkbenchView = ready ?? use(preload()).default
    return <WorkbenchView />
  }
  return { View, preload }
}

const workbenches = {
  cockpit: {
    title: '政经沙盘指挥台',
    tab: '政经指挥',
    description: '调整制度参数、注入外生冲击，核查国民经济账本。',
    Icon: LayoutDashboard,
    view: deferredView(() => import('./views/Cockpit')),
  },
  terminal: {
    title: '宏观行情与价格对照',
    tab: '宏观行情',
    description: '追踪指数和基本面估值，比较十二部门的价格与劳动价值。',
    Icon: CandlestickChart,
    view: deferredView(() => import('./views/Terminal')),
  },
  spatial: {
    title: '空间物流与机制消融',
    tab: '空间与消融',
    description: '沿六条走廊检查物流负荷，比较部门投入关系和隔离试点。',
    Icon: Compass,
    view: deferredView(() => import('./views/Spatial')),
  },
  arena: {
    title: '制度竞技与历史回溯',
    tab: '竞技与回溯',
    description: '比较三种分配制度的推演结果，使用 DataFusion 查询历史月报。',
    Icon: Swords,
    view: deferredView(() => import('./views/Arena')),
  },
  chaos: {
    title: '混沌实验室与世界公理',
    tab: '混沌实验室',
    description: '配置世界规则，独立分析非线性模型的轨迹、稳定性与分岔。',
    Icon: Orbit,
    view: deferredView(() => import('./views/Chaos')),
  },
  contagion: {
    title: '中观双边传染网络',
    tab: '中观传染',
    description: '对比供应冲击下的信用政策，逐步追查逾期发票与银行减值的来源。',
    Icon: Network,
    view: deferredView(() => import('./views/Contagion')),
  },
} satisfies Record<
  Workbench,
  {
    title: string
    tab: string
    description: string
    Icon: typeof LayoutDashboard
    view: ReturnType<typeof deferredView>
  }
>

const tabIds = Object.keys(workbenches) as Workbench[]
const ignoreShortcut = 'input, textarea, select, [contenteditable]:not([contenteditable="false"]), [role="slider"]'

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
  const prevTab = useSession.getState().tab
  if (tab === prevTab && !focusId) return
  await workbenches[tab].view.preload().catch(() => undefined)
  if (navigationVersion !== version) return

  // Prevent stranded focus outline on previously clicked sidebar tab
  if (document.activeElement instanceof HTMLElement && document.activeElement.closest('.sidebar-nav')) {
    document.activeElement.blur()
  }

  const state = useSession.getState()
  if (focusId) {
    flushSync(() => state.setTab(tab))
    if (!focusElementById(focusId)) {
      requestAnimationFrame(() => { focusElementById(focusId) })
    }
    return
  }

  const prevIdx = tabIds.indexOf(prevTab)
  const nextIdx = tabIds.indexOf(tab)
  document.documentElement.dataset.navDir = nextIdx >= prevIdx ? 'forward' : 'backward'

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
  onToggleSidebar: () => void,
  onEscapeHideSidebar: () => void,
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
        onToggleSidebar()
        return
      }
      if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return
      const target = event.target instanceof Element ? event.target : null
      if (event.key === 'Escape') {
        if (target?.closest(ignoreShortcut)) {
          if (target instanceof HTMLElement) target.blur()
          return
        }
        event.preventDefault()
        onEscapeHideSidebar()
        return
      }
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
  }, [shortcutsLocked, onToggleSidebar, onEscapeHideSidebar, onTogglePalette, canTogglePalette])
}

function TransportBar() {
  const snapshot = useSession((state) => state.snapshot)
  const busy = useSession((state) => state.busy)
  const playing = useSession((state) => state.playing)
  const speed = useSession((state) => state.speed)
  const locked = !snapshot?.ledger.exact_conservation_ok
  const isPresetSpeed = PLAYBACK_SPEEDS.some((rate) => rate === speed)
  const [speedDraft, setSpeedDraft] = useState(() => (isPresetSpeed ? '' : formatSpeed(speed)))
  const [seedDraft, setSeedDraft] = useState(() => (snapshot ? String(snapshot.world_seed) : ''))
  const customSpeedInputRef = useRef<HTMLInputElement>(null)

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

  return (
    <LayoutGroup id="transport-bar">
      <div className="transport-bar" aria-label="模拟推演控制">
        <motion.button
          layout
          type="button"
          className="transport-play-btn"
          data-playing={playing || undefined}
          disabled={locked}
          aria-keyshortcuts="Space"
          aria-pressed={playing}
          title="播放或暂停 · Space"
          whileTap={{ scale: 0.96 }}
          transition={SPRING_SNAPPY}
          onClick={() => useSession.getState().setPlaying(!playing)}
        >
          <span className="transport-play-btn__icon">
            <AnimatePresence mode="wait" initial={false}>
              {playing ? (
                <motion.span
                  key="pause"
                  initial={{ opacity: 0, scale: 0.65, filter: 'blur(2px)' }}
                  animate={{ opacity: 1, scale: 1, filter: 'blur(0px)' }}
                  exit={{ opacity: 0, scale: 0.65, filter: 'blur(2px)' }}
                  transition={{ duration: 0.16, ease: EASE_FLUID }}
                >
                  <Pause size={12} aria-hidden />
                </motion.span>
              ) : (
                <motion.span
                  key="play"
                  initial={{ opacity: 0, scale: 0.65, filter: 'blur(2px)' }}
                  animate={{ opacity: 1, scale: 1, filter: 'blur(0px)' }}
                  exit={{ opacity: 0, scale: 0.65, filter: 'blur(2px)' }}
                  transition={{ duration: 0.16, ease: EASE_FLUID }}
                >
                  <Play size={12} aria-hidden />
                </motion.span>
              )}
            </AnimatePresence>
          </span>
          <AnimatePresence mode="wait" initial={false}>
            <motion.span
              key={playing ? 'pause-text' : 'play-text'}
              initial={{ opacity: 0, y: 3 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -3 }}
              transition={{ duration: 0.14, ease: EASE_FLUID }}
            >
              {playing ? '暂停' : '播放'}
            </motion.span>
          </AnimatePresence>
        </motion.button>

        <div className="transport-console" data-playing={playing || undefined}>
          {snapshot && (
            <>
              <motion.div
                layout
                transition={SPRING_FLUID}
                className="tick-morph-pill"
                data-playing={playing || undefined}
                aria-live="polite"
              >
                <AnimatePresence mode="popLayout" initial={false}>
                  {playing && (
                    <motion.span
                      key="wave"
                      className="live-waveform"
                      initial={{ opacity: 0, width: 0, scale: 0.7 }}
                      animate={{ opacity: 1, width: 'auto', scale: 1 }}
                      exit={{ opacity: 0, width: 0, scale: 0.7 }}
                      transition={SPRING_FLUID}
                      aria-hidden="true"
                    >
                      <i /><i /><i />
                    </motion.span>
                  )}
                </AnimatePresence>
                <motion.span layout="position" className="tick-morph-pill__value">
                  T{snapshot.tick}
                </motion.span>
                <AnimatePresence mode="popLayout" initial={false}>
                  {playing && (
                    <motion.span
                      key="live-tag"
                      className="tick-morph-pill__live"
                      initial={{ opacity: 0, x: -4 }}
                      animate={{ opacity: 1, x: 0 }}
                      exit={{ opacity: 0, x: -4 }}
                      transition={{ duration: 0.2, ease: EASE_FLUID }}
                    >
                      {formatSpeed(speed)}×
                    </motion.span>
                  )}
                </AnimatePresence>
              </motion.div>
              <span className="transport-sep" aria-hidden="true" />
            </>
          )}

          <div className="speed-segment" aria-label="播放速度" role="group">
            {PLAYBACK_SPEEDS.map((rate) => {
              const active = speed === rate
              return (
                <button
                  key={rate}
                  type="button"
                  className="speed-segment__btn"
                  aria-pressed={active}
                  onClick={() => useSession.getState().setSpeed(rate)}
                >
                  {active && (
                    <motion.span
                      layoutId="speed-active-pill"
                      className="speed-segment__bg"
                      transition={SPRING_SNAPPY}
                      aria-hidden="true"
                    />
                  )}
                  <span>{rate}×</span>
                </button>
              )
            })}
            {!isPresetSpeed && (
              <button
                type="button"
                className="speed-segment__btn"
                aria-pressed="true"
                title="点击编辑自定义倍速"
                onClick={() => {
                  customSpeedInputRef.current?.focus()
                  customSpeedInputRef.current?.select()
                }}
              >
                <motion.span
                  layoutId="speed-active-pill"
                  className="speed-segment__bg"
                  transition={SPRING_SNAPPY}
                  aria-hidden="true"
                />
                <span>{formatSpeed(speed)}×</span>
              </button>
            )}
            <form
              className="speed-segment__popover"
              onSubmit={(event) => {
                event.preventDefault()
                if (commitSpeed()) customSpeedInputRef.current?.blur()
              }}
            >
              <label className="speed-segment__popover-label" htmlFor="custom-speed">自定倍速</label>
              <span className="speed-segment__popover-field">
                <input
                  ref={customSpeedInputRef}
                  id="custom-speed"
                  type="text"
                  inputMode="decimal"
                  aria-label={`自定义播放倍数（${MIN_SPEED}–${MAX_SPEED}×）`}
                  title={`自定义倍速（${MIN_SPEED}–${MAX_SPEED}×）· 回车应用`}
                  placeholder="0.5–60"
                  value={speedDraft}
                  onChange={(event) => setSpeedDraft(event.target.value)}
                  onBlur={(event) => {
                    const next = event.relatedTarget as Node | null
                    if (next && event.currentTarget.closest('.speed-segment')?.contains(next)) return
                    void commitSpeed()
                  }}
                  onKeyDown={(event) => {
                    if (event.key === 'Escape') {
                      setSpeedDraft(isPresetSpeed ? '' : formatSpeed(speed))
                      event.currentTarget.blur()
                    }
                  }}
                />
                <span aria-hidden>×</span>
              </span>
              <button type="submit" className="speed-segment__popover-apply">应用</button>
            </form>
          </div>

          <span className="transport-sep" aria-hidden="true" />

          <motion.div layout transition={SPRING_FLUID} className="step-segment" role="group" aria-label="步进推演">
            <button
              type="button"
              className="step-segment__btn"
              disabled={locked || busy > 0}
              aria-keyshortcuts="ArrowRight"
              title="向前推演一个月 · →"
              onClick={() => tick(1)}
            >
              +1月
            </button>
            <button
              type="button"
              className="step-segment__btn"
              disabled={locked || busy > 0}
              onClick={() => tick(12)}
            >
              +12月
            </button>
          </motion.div>

          <span className="transport-sep" aria-hidden="true" />

          <motion.form
            layout
            transition={SPRING_FLUID}
            className="seed-segment"
            aria-label="世界种子"
            onSubmit={(event) => {
              event.preventDefault()
              commitSeed()
            }}
          >
            <label className="sr-only" htmlFor="world-seed">世界种子</label>
            <span className="seed-segment__prefix" aria-hidden>#</span>
            <input
              id="world-seed"
              type="text"
              inputMode="numeric"
              aria-label="自定义世界种子"
              title="输入非负整数并回车重置世界"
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
              <button
                type="submit"
                className="seed-segment__btn seed-segment__apply"
                disabled={!snapshot || busy > 0}
                aria-label="应用自定义世界种子"
                title={`以种子 #${parsedSeed} 重置世界`}
              >
                <Check size={12} aria-hidden />
              </button>
            )}
            <button
              type="button"
              className="seed-segment__btn"
              disabled={!snapshot || busy > 0}
              aria-label="随机世界种子"
              title="生成随机种子并重置世界"
              onClick={() => {
                if (!snapshot || busy > 0) return
                void resetWorld(randomWorldSeed(snapshot.world_seed)).catch(() => undefined)
              }}
            >
              <Dices size={13} aria-hidden />
            </button>
          </motion.form>
        </div>
      </div>
    </LayoutGroup>
  )
}

function Sidebar({
  tab,
  mode,
  width,
  resizing,
  tour,
  onStartResize,
  onResetWidth,
  toggleMode,
  toggleTour,
  openSaves,
  openNarrator,
  openPalette,
}: {
  tab: Workbench
  mode: SidebarMode
  width: number
  resizing: boolean
  tour: boolean
  onStartResize: (event: ReactPointerEvent<HTMLDivElement>) => void
  onResetWidth: () => void
  toggleMode: () => void
  toggleTour: () => void
  openSaves: () => void
  openNarrator: () => void
  openPalette: () => void
}) {
  const snapshot = useSession((state) => state.snapshot)
  const playing = useSession((state) => state.playing)
  const theme = useSession((state) => state.theme)
  const narratorStreaming = useNarrator((state) => state.streaming)
  const narratorUnread = useNarrator((state) => state.unreadCount)

  const compact = mode === 'compact'
  const hidden = mode === 'hidden'
  const targetWidth = hidden ? 0 : compact ? SIDEBAR_ICON_WIDTH : width

  const conserved = snapshot ? (snapshot.ledger.exact_conservation_ok && snapshot.ledger.net_financial_assets_raw === '0') : true
  const shocked = Boolean(snapshot?.shock_ticks_remaining && snapshot.shock_ticks_remaining > 0)
  const school = snapshot?.economic_schools?.find((option) => option.id === snapshot.active_economic_school)
  const schoolLabel = school?.label_zh ?? '自定义闭合'
  const themeLabel = theme === 'daylight' ? '切换深色 Obsidian' : '切换浅色 Daylight'

  return (
    <motion.aside
      className="app-sidebar"
      data-compact={compact || undefined}
      data-hidden={hidden || undefined}
      data-resizing={resizing || undefined}
      inert={hidden}
      animate={{ width: targetWidth, opacity: hidden ? 0 : 1 }}
      transition={resizing ? { duration: 0 } : SPRING_FLUID}
      aria-label="主导航栏"
    >
      <div className="sidebar-inner">
        <div className="sidebar-head">
          <div className="sidebar-brand" title="SocioSim · 计算政治经济学引擎">
            <SocioSimLogo size={26} playing={playing} conserved={conserved} shocked={shocked} />
            {!compact && <span className="sidebar-brand__name">SocioSim</span>}
          </div>
          <button
            type="button"
            className="sidebar-collapse-btn"
            aria-expanded={!compact}
            aria-keyshortcuts="Alt+H Escape"
            aria-label={compact ? '展开侧边栏' : '收起为图标栏'}
            title={compact ? '展开侧边栏 · Alt+H' : '收起为图标栏 · Alt+H（Esc 隐藏）'}
            onClick={toggleMode}
          >
            {compact ? <PanelLeftOpen size={14} aria-hidden /> : <PanelLeftClose size={14} aria-hidden />}
          </button>
        </div>

        {!tour && (
          <div className="sidebar-search-wrap">
            <button
              type="button"
              className="sidebar-search-btn"
              aria-keyshortcuts="Control+K Meta+K"
              title="全局研究指令台 · Ctrl+K"
              onClick={openPalette}
            >
              <Search size={13} aria-hidden />
              {!compact && (
                <>
                  <span>指令搜索…</span>
                  <kbd>⌘K</kbd>
                </>
              )}
            </button>
          </div>
        )}

        {!tour && (
          <div className="sidebar-section">
            {!compact && <div className="sidebar-section__label">工作台</div>}
            <Tabs.List className="sidebar-nav" aria-label="工作台切换">
              {tabIds.map((id, index) => {
                const item = workbenches[id]
                const Icon = item.Icon
                const active = id === tab
                const prepare = () => { void item.view.preload().catch(() => undefined) }
                return (
                  <Tabs.Trigger
                    key={id}
                    value={id}
                    className="sidebar-nav-item"
                    data-workbench={id}
                    aria-label={item.title}
                    title={compact ? `${item.title} (${index + 1})` : item.description}
                    aria-keyshortcuts={String(index + 1)}
                    onPointerEnter={prepare}
                    onFocus={prepare}
                    onMouseUp={(e) => e.currentTarget.blur()}
                  >
                    {active && (
                      <motion.span
                        layoutId="sidebar-active-surface"
                        className="sidebar-active-bg"
                        transition={SPRING_SNAPPY}
                        aria-hidden="true"
                      />
                    )}
                    <Icon size={15} className="sidebar-nav-item__icon" aria-hidden />
                    {!compact && (
                      <>
                        <span className="sidebar-nav-item__label">{item.tab}</span>
                        <kbd className="sidebar-nav-item__kbd" aria-hidden>{index + 1}</kbd>
                      </>
                    )}
                  </Tabs.Trigger>
                )
              })}
            </Tabs.List>
          </div>
        )}

        <div className="sidebar-section sidebar-section--tools">
          {!compact && <div className="sidebar-section__label">辅助工具</div>}
          <button
            type="button"
            className="sidebar-tool-btn"
            title="市场变化自然语言归因讲述"
            onClick={openNarrator}
          >
            <Newspaper size={14} aria-hidden />
            {!compact && <span className="sidebar-tool-btn__label">市场归因</span>}
            {narratorStreaming ? (
              <span className="narrator-nav-badge" aria-label="归因生成中">…</span>
            ) : narratorUnread > 0 ? (
              <span className="narrator-nav-badge" aria-label={`${narratorUnread} 条未读归因`}>{narratorUnread}</span>
            ) : null}
          </button>

          <button
            type="button"
            className="sidebar-tool-btn"
            title="世界存档与时间回溯"
            onClick={openSaves}
          >
            <History size={14} aria-hidden />
            {!compact && <span className="sidebar-tool-btn__label">存档回溯</span>}
          </button>

          <button
            type="button"
            className="sidebar-tool-btn"
            data-active={tour || undefined}
            data-mode-toggle
            aria-expanded={tour}
            title={tour ? '返回工作台模式' : '打开交互式导览'}
            onClick={toggleTour}
          >
            {tour ? <LayoutTemplate size={14} aria-hidden /> : <BookOpen size={14} aria-hidden />}
            {!compact && <span className="sidebar-tool-btn__label">{tour ? '工作台模式' : '导览模式'}</span>}
          </button>
        </div>

        <div className="sidebar-foot">
          {snapshot && !compact && (
            <div className="sidebar-status-meta">
              <div className="sidebar-sfc" data-conserved={conserved} title="Rust i128 固定点净金融资产守恒检验">
                {conserved ? <ShieldCheck size={12} aria-hidden /> : <ShieldAlert size={12} aria-hidden />}
                <span className="mono">{conserved ? 'SFC ≡ 0' : `Δ ${snapshot.ledger.net_financial_assets_raw}`}</span>
              </div>
              <div className="sidebar-school" title={schoolLabel}>{schoolLabel}</div>
            </div>
          )}
          <button
            type="button"
            className="sidebar-theme-btn"
            aria-label={themeLabel}
            title={themeLabel}
            onClick={(event) => {
              const state = useSession.getState()
              state.setTheme(state.theme === 'daylight' ? 'obsidian' : 'daylight', event.currentTarget)
            }}
          >
            {theme === 'daylight' ? <Sun size={14} aria-hidden /> : <Moon size={14} aria-hidden />}
            {!compact && <span>{theme === 'daylight' ? '浅色' : '深色'}</span>}
          </button>
        </div>
      </div>

      {/* Mouse Drag-to-Resize Rail */}
      {!hidden && (
        <div
          className="sidebar-resizer"
          role="separator"
          aria-orientation="vertical"
          aria-label="拖拽调整侧边栏宽度（双击重置）"
          title="拖拽调整侧边栏宽度 · 双击重置默认宽度"
          onPointerDown={onStartResize}
          onDoubleClick={onResetWidth}
        />
      )}
    </motion.aside>
  )
}

class WorkbenchBoundary extends Component<{ children: ReactNode }, { error: string | null }> {
  state = { error: null } as { error: string | null }
  static getDerivedStateFromError(error: unknown) {
    return { error: error instanceof Error ? error.message : String(error) }
  }
  render() {
    return this.state.error ? (
      <Banner>
        工作台无法加载。{this.state.error}{' '}
        <Button variant="ghost" onClick={() => window.location.reload()}>重载界面</Button>
      </Banner>
    ) : this.props.children
  }
}

function Notifications({ arena }: { arena: boolean }) {
  const toasts = useSession((state) => state.toasts)
  const dismiss = useSession((state) => state.dismissToast)
  return (
    <Toast.Provider duration={4800}>
      {toasts.map((toast) => (
        <Toast.Root
          className="toast"
          key={toast.id}
          data-tone={toast.tone}
          open
          duration={toast.tone === 'error' ? 9000 : 4800}
          onOpenChange={(open) => { if (!open) dismiss(toast.id) }}
        >
          <Toast.Description className="toast-content">{toast.message}</Toast.Description>
          <Toast.Close asChild>
            <Button variant="ghost" aria-label="关闭通知"><X size={15} aria-hidden /></Button>
          </Toast.Close>
        </Toast.Root>
      ))}
      <Toast.Viewport className="toast-viewport" data-arena={arena || undefined} label="通知（{hotkey}）" />
    </Toast.Provider>
  )
}

function WorkbenchLoading({ title }: { title: string }) {
  return <div className="workbench-loading"><StageLoader active title={title} /></div>
}

export default function App() {
  const [splashOpen, setSplashOpen] = useState(shouldShowSplash)
  const [tour, setTour] = useState(false)
  const [sidebarMode, setSidebarMode] = useState<SidebarMode>('expanded')
  const [sidebarWidth, setSidebarWidth] = useState(readSavedSidebarWidth)
  const [resizing, setResizing] = useState(false)
  const lastVisibleModeRef = useRef<'expanded' | 'compact'>('expanded')

  const [savesOpen, setSavesOpen] = useState(false)
  const [narratorOpen, setNarratorOpen] = useState(false)
  const [paletteOpen, setPaletteOpen] = useState(false)

  const heading = useRef<HTMLHeadingElement>(null)
  const tourHeading = useRef<HTMLHeadingElement>(null)
  const stage = useRef<HTMLDivElement>(null)
  const focusMode = useRef(false)

  const toggleSidebarMode = useCallback(() => {
    setSidebarMode((prev) => {
      if (prev === 'hidden') return lastVisibleModeRef.current
      const next = prev === 'expanded' ? 'compact' : 'expanded'
      lastVisibleModeRef.current = next
      return next
    })
  }, [])

  const toggleHideSidebarEsc = useCallback(() => {
    setSidebarMode((prev) => {
      if (prev === 'hidden') return lastVisibleModeRef.current
      lastVisibleModeRef.current = prev
      return 'hidden'
    })
  }, [])

  const startSidebarResize = useCallback((event: ReactPointerEvent<HTMLDivElement>) => {
    event.preventDefault()
    const startX = event.clientX
    const startW = sidebarMode === 'compact' ? SIDEBAR_ICON_WIDTH : sidebarWidth
    setResizing(true)
    document.body.style.cursor = 'col-resize'
    document.body.style.userSelect = 'none'

    let latestWidth = startW
    let snappedCompact = sidebarMode === 'compact'

    const onMove = (e: PointerEvent) => {
      const nextRaw = startW + (e.clientX - startX)
      if (nextRaw < SIDEBAR_SNAP_COLLAPSE) {
        snappedCompact = true
        setSidebarMode('compact')
      } else {
        snappedCompact = false
        const clamped = Math.max(SIDEBAR_MIN, Math.min(SIDEBAR_MAX, Math.round(nextRaw)))
        latestWidth = clamped
        setSidebarMode('expanded')
        setSidebarWidth(clamped)
      }
    }

    const onUp = () => {
      setResizing(false)
      document.body.style.cursor = ''
      document.body.style.userSelect = ''
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', onUp)
      window.removeEventListener('pointercancel', onUp)
      if (!snappedCompact) {
        lastVisibleModeRef.current = 'expanded'
        try { localStorage.setItem(SIDEBAR_STORAGE_KEY, String(latestWidth)) } catch { /* ignore */ }
      } else {
        lastVisibleModeRef.current = 'compact'
      }
    }

    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', onUp)
    window.addEventListener('pointercancel', onUp)
  }, [sidebarMode, sidebarWidth])

  const resetSidebarWidth = useCallback(() => {
    setSidebarMode('expanded')
    setSidebarWidth(SIDEBAR_DEFAULT)
    lastVisibleModeRef.current = 'expanded'
    try { localStorage.setItem(SIDEBAR_STORAGE_KEY, String(SIDEBAR_DEFAULT)) } catch { /* ignore */ }
  }, [])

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

  useTransport(
    splashOpen || tour || savesOpen || narratorOpen || paletteOpen,
    toggleSidebarMode,
    toggleHideSidebarEsc,
    togglePalette,
    !splashOpen && !tour,
  )

  const tab = useSession((state) => state.tab)
  const snapshot = useSession((state) => state.snapshot)
  const playing = useSession((state) => state.playing)
  const loading = useSession((state) => state.loading)
  const connectionError = useSession((state) => state.connectionError)
  const [visited, setVisited] = useState<ReadonlySet<Workbench>>(() => new Set(['cockpit']))
  const current = workbenches[tab]
  const conserved = snapshot ? (snapshot.ledger.exact_conservation_ok && snapshot.ledger.net_financial_assets_raw === '0') : true
  const shocked = Boolean(snapshot?.shock_ticks_remaining && snapshot.shock_ticks_remaining > 0)

  useEffect(() => {
    useNarrator.getState().setDrawerOpen(narratorOpen)
  }, [narratorOpen])

  useEffect(() => {
    useNarrator.getState().observeSnapshot(snapshot, narratorOpen)
  }, [snapshot, narratorOpen])

  useEffect(() => {
    setVisited((previous) => (previous.has(tab) ? previous : new Set([...previous, tab])))
  }, [tab])

  useLayoutEffect(() => {
    if (stage.current) stage.current.scrollTop = 0
  }, [tab, tour])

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

  const sidebarHidden = sidebarMode === 'hidden'

  return (
    <MotionConfig reducedMotion="user" transition={{ duration: 0.3, ease: EASE_FLUID }}>
      {splashOpen && <Splash onEnter={closeSplash} />}
      <div className="instrument-shell" inert={splashOpen}>
        <WorkbenchNavigation value={selectWorkbench}>
          <Tabs.Root
            className="app-frame"
            data-sidebar-hidden={sidebarHidden || undefined}
            orientation="vertical"
            value={tab}
            activationMode="automatic"
            onValueChange={(value) => void selectWorkbench(value as Workbench)}
          >
            <Sidebar
              tab={tab}
              mode={sidebarMode}
              width={sidebarWidth}
              resizing={resizing}
              tour={tour}
              onStartResize={startSidebarResize}
              onResetWidth={resetSidebarWidth}
              toggleMode={toggleSidebarMode}
              toggleTour={tour ? () => closeTour() : openTour}
              openSaves={() => setSavesOpen(true)}
              openNarrator={() => setNarratorOpen(true)}
              openPalette={() => setPaletteOpen(true)}
            />

            <div className="workspace-frame" data-playing={playing || undefined}>
              {!tour && (
                <header className="workspace-topbar">
                  <div className="topbar-context">
                    <AnimatePresence initial={false}>
                      {sidebarHidden && (
                        <motion.button
                          type="button"
                          className="topbar-reveal-btn"
                          initial={{ opacity: 0, width: 0, marginRight: -6 }}
                          animate={{ opacity: 1, width: 'auto', marginRight: 0 }}
                          exit={{ opacity: 0, width: 0, marginRight: -6 }}
                          transition={SPRING_FLUID}
                          aria-label="显示侧边栏"
                          title="显示侧边栏 · Esc 或 Alt+H"
                          onClick={toggleHideSidebarEsc}
                        >
                          <SocioSimLogo size={20} playing={playing} conserved={conserved} shocked={shocked} interactive={false} />
                          <PanelLeftOpen size={14} aria-hidden />
                        </motion.button>
                      )}
                    </AnimatePresence>
                    <h1 ref={heading} className="topbar-title" tabIndex={-1}>
                      {current.title}
                    </h1>
                    <span className="topbar-divider" aria-hidden="true" />
                    <WorkbenchTelemetry workbench={tab} />
                  </div>
                  <TransportBar />
                </header>
              )}

              {tour && (
                <Suspense fallback={<Empty>正在打开导览…</Empty>}>
                  <Tour onExit={closeTour} heading={tourHeading} />
                </Suspense>
              )}

              <main className="workspace-main" hidden={tour}>
                {connectionError && (
                  <div className="connection-banner">
                    <Banner>
                      {connectionError}{' '}
                      <Button variant="ghost" disabled={loading} onClick={() => void loadState()}>重新连接</Button>
                    </Banner>
                  </div>
                )}

                <div
                  className="workbench-stage"
                  ref={stage}
                  aria-label={current.title}
                >
                  <div className="stage-inner">
                    {tabIds.map((id) => {
                      const isActive = id === tab
                      const { View } = workbenches[id].view
                      const keepMounted = id === 'cockpit' || id === 'terminal' || id === 'arena'
                      if (!isActive && (!keepMounted || !visited.has(id))) return null
                      return (
                        <Tabs.Content
                          key={id}
                          className="workbench-content"
                          value={id}
                          forceMount={keepMounted ? true : undefined}
                          hidden={!isActive}
                        >
                          {snapshot ? (
                            <WorkbenchBoundary>
                              <Suspense fallback={<WorkbenchLoading title="正在加载工作台" />}>
                                <View />
                              </Suspense>
                            </WorkbenchBoundary>
                          ) : connectionError ? (
                            <Empty>等待服务重新连接</Empty>
                          ) : (
                            <WorkbenchLoading title="正在读取世界快照" />
                          )}
                        </Tabs.Content>
                      )
                    })}
                  </div>
                </div>
              </main>
            </div>

            <Notifications arena={tab === 'arena'} />
            <ScenarioDropOverlay disabled={splashOpen} />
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
              onToggleMasthead={toggleSidebarMode}
              onStep={(ticks) => tick(ticks)}
            />
          </Tabs.Root>
        </WorkbenchNavigation>
      </div>
    </MotionConfig>
  )
}
