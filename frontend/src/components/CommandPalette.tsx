import { AnimatePresence, motion } from 'motion/react'
import { Search } from 'lucide-react'
import { useEffect, useMemo, useRef, useState } from 'react'
import { EASE_FLUID, SPRING_FLUID } from '../lib/morph'
import { mutate, useSession } from '../lib/store'
import type { Workbench } from '../lib/store'
import type { PolicyAnchor } from '../lib/types'

interface CommandItem {
  id: string
  group: string
  label: string
  hint?: string
  keywords: string
  disabled?: boolean
  run: () => void
}

const ANCHOR_ITEMS: readonly [PolicyAnchor, string, string][] = [
  ['market', '装载制度锚点：市场基准', 'market benchmark anchor 市场 基准'],
  ['keynesian', '装载制度锚点：凯恩斯', 'keynesian fiscal anchor 凯恩斯'],
  ['ogas', '装载制度锚点：OGAS', 'ogas telemetry plan anchor 计划'],
  ['angang', '装载制度锚点：社会民主', 'angang social democracy 社会民主'],
]

export function CommandPalette({
  open,
  onClose,
  onSelectWorkbench,
  onOpenSaves,
  onToggleMasthead,
  onStep,
}: {
  open: boolean
  onClose: () => void
  onSelectWorkbench: (tab: Workbench, focusId?: string) => void
  onOpenSaves: () => void
  onToggleMasthead: () => void
  onStep: (ticks: number) => void
}) {
  const snapshot = useSession((state) => state.snapshot)
  const playing = useSession((state) => state.playing)
  const theme = useSession((state) => state.theme)
  const busy = useSession((state) => state.busy)
  const [query, setQuery] = useState('')
  const [activeIndex, setActiveIndex] = useState(0)
  const inputRef = useRef<HTMLInputElement>(null)

  useEffect(() => {
    if (!open) return
    setQuery('')
    setActiveIndex(0)
    requestAnimationFrame(() => inputRef.current?.focus())
  }, [open])

  const commands = useMemo<CommandItem[]>(() => {
    const locked = !snapshot?.ledger.exact_conservation_ok
    const items: CommandItem[] = [
      { id: 'wb-cockpit', group: '工作台切换', label: '1 · 政经沙盘指挥台', hint: '快捷键 1', keywords: 'cockpit gdp sfc sankey ledger 政经 指挥', run: () => onSelectWorkbench('cockpit') },
      { id: 'wb-terminal', group: '工作台切换', label: '2 · 宏观行情与价格对照', hint: '快捷键 2', keywords: 'terminal kline bh98 eqi cpi melt 行情 价格', run: () => onSelectWorkbench('terminal') },
      { id: 'wb-spatial', group: '工作台切换', label: '3 · 空间物流与机制消融', hint: '快捷键 3', keywords: 'spatial map corridor klems ablation 空间 物流 消融', run: () => onSelectWorkbench('spatial') },
      { id: 'wb-arena', group: '工作台切换', label: '4 · 制度竞技与历史回溯', hint: '快捷键 4', keywords: 'arena sql datafusion ai 竞技 回溯', run: () => onSelectWorkbench('arena') },
      { id: 'wb-chaos', group: '工作台切换', label: '5 · 混沌实验室与世界公理', hint: '快捷键 5', keywords: 'chaos physics lyapunov 混沌 物理 学派', run: () => onSelectWorkbench('chaos') },
      { id: 'wb-contagion', group: '工作台切换', label: '6 · 中观双边传染网络', hint: '快捷键 6', keywords: 'contagion meso lolr bank 传染 信用 银行', run: () => onSelectWorkbench('contagion') },
      { id: 'wb-credit-rules', group: '工作台切换', label: '定位：银行工资授信设置', hint: '混沌实验室', keywords: 'payroll credit rules 银行 工资 授信 规则', run: () => onSelectWorkbench('chaos', 'chaos-credit-rules') },

      {
        id: 'sim-play', group: '模拟控制', label: playing ? '暂停模拟播放' : '开始模拟播放', hint: 'Space',
        keywords: 'play pause space 播放 暂停', disabled: locked,
        run: () => useSession.getState().setPlaying(!playing),
      },
      {
        id: 'sim-step-1', group: '模拟控制', label: '向前推演 +1 个月', hint: '→',
        keywords: 'step tick 1 month 推演 前进 一月', disabled: locked || busy > 0,
        run: () => onStep(1),
      },
      {
        id: 'sim-step-12', group: '模拟控制', label: '向前推演 +12 个月',
        keywords: 'step tick 12 year 推演 前进 一年 十二月', disabled: locked || busy > 0,
        run: () => onStep(12),
      },
      {
        id: 'sim-theme', group: '模拟控制', label: theme === 'daylight' ? '切换至深色 Obsidian 主题' : '切换至浅色 Daylight 主题',
        keywords: 'theme obsidian daylight dark light 主题 深色 浅色',
        run: () => useSession.getState().setTheme(theme === 'daylight' ? 'obsidian' : 'daylight'),
      },
      {
        id: 'sim-saves', group: '模拟控制', label: '打开世界存档与时间回溯',
        keywords: 'save snapshot history restore 存档 回溯',
        run: onOpenSaves,
      },
      {
        id: 'ui-sidebar', group: '模拟控制', label: '展开 / 折叠侧边导航栏（Esc 自动隐藏）', hint: 'Alt+H / Esc',
        keywords: 'sidebar nav fold hide 侧边栏 收起 展开 隐藏',
        run: onToggleMasthead,
      },
    ]

    for (const [anchor, label, keywords] of ANCHOR_ITEMS) {
      items.push({
        id: `anchor-${anchor}`,
        group: '制度参考锚点',
        label,
        hint: snapshot?.active_policy_anchor === anchor ? '当前激活' : undefined,
        keywords,
        disabled: busy > 0 || !snapshot,
        run: () => void mutate('/api/anchor', { anchor }).catch(() => undefined),
      })
    }

    for (const option of snapshot?.shock_options ?? []) {
      const isNone = option.id === 'None'
      items.push({
        id: `shock-${option.id}`,
        group: '外生冲击',
        label: isNone ? '解除当前外生冲击' : `注入外生冲击：${option.label_zh}（10 月）`,
        hint: snapshot?.active_shock === option.id && snapshot.shock_ticks_remaining ? `剩余 ${snapshot.shock_ticks_remaining} 月` : undefined,
        keywords: `shock ${option.id} ${option.label_zh} 冲击`,
        disabled: busy > 0 || !snapshot,
        run: () => void mutate('/api/shock', { shock: option.id, duration: isNone ? 0 : 10 }).catch(() => undefined),
      })
    }

    return items
  }, [snapshot, playing, theme, busy, onSelectWorkbench, onOpenSaves, onToggleMasthead, onStep])

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase()
    if (!q) return commands
    return commands.filter((item) => item.label.toLowerCase().includes(q) || item.keywords.toLowerCase().includes(q))
  }, [commands, query])

  const clampedIndex = filtered.length > 0 ? Math.min(activeIndex, filtered.length - 1) : 0

  const execute = (item: CommandItem | undefined) => {
    if (!item || item.disabled) return
    onClose()
    item.run()
  }

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          className="command-backdrop"
          role="presentation"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.2, ease: EASE_FLUID }}
          onMouseDown={(event) => {
            if (event.target === event.currentTarget) onClose()
          }}
        >
          <motion.div
            className="command-dialog"
            role="dialog"
            aria-modal="true"
            aria-label="全局研究指令台"
            style={{ transformOrigin: 'top center' }}
            initial={{ opacity: 0, y: -8, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -5, scale: 0.97 }}
            transition={SPRING_FLUID}
            onKeyDown={(event) => {
              if (event.key === 'Escape') {
                event.preventDefault()
                onClose()
              } else if (event.key === 'ArrowDown') {
                event.preventDefault()
                setActiveIndex((prev) => (filtered.length ? (prev + 1) % filtered.length : 0))
              } else if (event.key === 'ArrowUp') {
                event.preventDefault()
                setActiveIndex((prev) => (filtered.length ? (prev - 1 + filtered.length) % filtered.length : 0))
              } else if (event.key === 'Enter') {
                event.preventDefault()
                execute(filtered[clampedIndex])
              }
            }}
          >
            <div className="command-input-row">
              <Search size={15} aria-hidden />
              <input
                ref={inputRef}
                type="text"
                value={query}
                placeholder="搜索工作台、制度锚点、外生冲击或模拟指令…"
                aria-label="搜索指令"
                onChange={(event) => {
                  setQuery(event.target.value)
                  setActiveIndex(0)
                }}
              />
              <kbd>ESC</kbd>
            </div>
            <div className="command-list" role="listbox" aria-label="可用指令">
              {filtered.length === 0 ? (
                <div className="command-empty">未找到匹配「{query}」的指令</div>
              ) : (
                filtered.map((item, idx) => {
                  const prevGroup = idx > 0 ? filtered[idx - 1].group : null
                  return (
                    <div key={item.id}>
                      {item.group !== prevGroup && <div className="command-group-label">{item.group}</div>}
                      <button
                        type="button"
                        role="option"
                        aria-selected={idx === clampedIndex}
                        data-active={idx === clampedIndex || undefined}
                        disabled={item.disabled}
                        className="command-item"
                        onMouseEnter={() => setActiveIndex(idx)}
                        onClick={() => execute(item)}
                      >
                        <span>{item.label}</span>
                        {item.hint && <small>{item.hint}</small>}
                      </button>
                    </div>
                  )
                })
              )}
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  )
}
