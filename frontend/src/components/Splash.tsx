import { motion } from 'motion/react'
import { useEffect, useRef, useState } from 'react'
import { CornerDownLeft, Moon, Sun } from 'lucide-react'

import { SPRING_SNAPPY } from '../lib/morph'
import { useSession } from '../lib/store'
import { MagneticButton } from './MagneticButton'
import { SocioSimLogo } from './SocioSimLogo'
import { createAsciiStage } from './SplashManifold'
import type { AsciiForm, AsciiPalette } from './SplashManifold'

const FORMS: readonly [AsciiForm, string][] = [
  ['manifold', '平衡流形'],
  ['attractor', '混沌吸引'],
  ['sphere', '复式球面'],
]

export { SocioSimLogo as InstrumentMark }

export function shouldShowSplash() {
  try { return sessionStorage.getItem('sociosim-m3-entered') !== '1' } catch { return true }
}

function SplashDiagnostics() {
  const snapshot = useSession((state) => state.snapshot)
  const failed = useSession((state) => Boolean(state.connectionError))
  const ledger = snapshot?.ledger
  const balanced = ledger?.exact_conservation_ok && ledger.net_financial_assets_raw === '0'
  return (
    <div className="splash-foot splash-diagnostics" role="status" aria-label="启动诊断">
      {snapshot ? (
        <>
          <span data-balanced={Boolean(balanced)}>
            {balanced ? 'SFC ≡ 0_i128' : `SFC Δ ${ledger?.net_financial_assets_raw}_i128`}
          </span>
          <span>KLEMS {snapshot.a_matrix.length}×{snapshot.a_matrix[0]?.length ?? 0}</span>
          <span>{snapshot.regions.length} Regions</span>
          <span>Seed #{snapshot.world_seed}</span>
          <span>T{snapshot.tick}</span>
        </>
      ) : (
        <span>{failed ? '连接中断 · 等待重试' : '正在读取 Rust 世界快照…'}</span>
      )}
    </div>
  )
}

function readAsciiPalette(isDaylight: boolean): AsciiPalette {
  if (isDaylight) {
    return {
      shadow: '#b6ada0',
      mid: '#0f766e',
      highlight: '#c44820',
      crest: '#1c2126',
      wake: '#8c6422',
    }
  }
  return {
    shadow: '#4a5361',
    mid: '#4aa68b',
    highlight: '#d46233',
    crest: '#eae6dc',
    wake: '#c9a461',
  }
}

export function Splash({ onEnter }: { onEnter: () => void }) {
  const theme = useSession((state) => state.theme)
  const splashRef = useRef<HTMLDivElement>(null)
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const titleRef = useRef<HTMLDivElement>(null)
  const redraw = useRef<() => void>(() => {})
  const enterButton = useRef<HTMLButtonElement>(null)
  const stageRef = useRef<ReturnType<typeof createAsciiStage>>(null)
  const dragging = useRef<{ x: number; y: number; moved: boolean } | null>(null)
  const closing = useRef(false)
  const [leaving, setLeaving] = useState(false)
  const [form, setForm] = useState<AsciiForm>('manifold')

  function enter(skip = false) {
    if (closing.current) {
      if (skip) onEnter()
      return
    }
    try { sessionStorage.setItem('sociosim-m3-entered', '1') } catch { /* Session storage is optional. */ }
    if (skip || !stageRef.current || matchMedia('(prefers-reduced-motion: reduce)').matches) {
      onEnter()
      return
    }
    closing.current = true
    setLeaving(true)
  }

  useEffect(() => {
    enterButton.current?.focus({ preventScroll: true })
  }, [])

  useEffect(() => {
    const element = canvasRef.current
    if (!element) return
    const controller = createAsciiStage(element, readAsciiPalette(theme === 'daylight'))
    stageRef.current = controller
    return () => {
      controller?.dispose()
      stageRef.current = null
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    stageRef.current?.setPalette(readAsciiPalette(theme === 'daylight'))
    redraw.current()
  }, [theme])

  useEffect(() => {
    stageRef.current?.setForm(form)
    redraw.current()
  }, [form])

  useEffect(() => {
    const element = canvasRef.current
    const controller = stageRef.current
    const title = titleRef.current
    const body = title?.parentElement
    if (!element || !controller || !title || !body) return

    const target = document.querySelector('.sidebar-brand .instrument-mark')
    const motion = matchMedia('(prefers-reduced-motion: reduce)')
    let size: DOMRect
    let area: DOMRect

    let frame = 0
    let started: number | undefined

    const draw = (time: number) => {
      frame = 0
      started ??= time
      const progress = leaving ? (motion.matches ? 1 : Math.min(1, (time - started) / 480)) : 0
      if (size.width && size.height) {
        controller.draw(size.width, size.height, motion.matches ? 1400 : time, progress, area, motion.matches, leaving ? target?.getBoundingClientRect() : undefined)
      }
      if (progress === 1) onEnter()
      else if (!motion.matches) schedule()
    }
    function schedule() { if (!frame) frame = requestAnimationFrame(draw) }
    function measure() {
      size = element!.getBoundingClientRect()
      const stage = body!.getBoundingClientRect()
      const text = title!.getBoundingClientRect()
      const right = new DOMRect(text.right + 8 - size.left, stage.top - size.top, Math.max(0, stage.right - text.right - 16), stage.height)
      const above = new DOMRect(stage.left - size.left, stage.top - size.top, stage.width, Math.max(0, text.top - stage.top - 8))
      area = Math.min(right.width, right.height) >= Math.min(above.width, above.height) ? right : above
      schedule()
    }
    const observer = new ResizeObserver(measure)
    for (const node of [element, body, title]) observer.observe(node)
    motion.addEventListener('change', schedule)
    redraw.current = schedule
    measure()
    return () => {
      observer.disconnect()
      motion.removeEventListener('change', schedule)
      redraw.current = () => {}
      cancelAnimationFrame(frame)
    }
  }, [leaving, onEnter])

  function handleKeyDown(event: React.KeyboardEvent<HTMLDivElement>) {
    if (event.key === 'Escape') {
      event.preventDefault()
      enter(true)
      return
    }
    if (event.key !== 'Tab' || !splashRef.current) return
    const focusables = [...splashRef.current.querySelectorAll<HTMLElement>('button:not(:disabled)')]
    if (!focusables.length) return
    const first = focusables[0]
    const last = focusables[focusables.length - 1]
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault()
      last.focus()
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault()
      first.focus()
    }
  }

  return (
    <div
      ref={splashRef}
      className="splash"
      data-leaving={leaving}
      role="dialog"
      aria-modal="true"
      aria-labelledby="splash-title"
      onKeyDown={handleKeyDown}
      onPointerDown={(event) => {
        const target = event.target as HTMLElement | null
        if (target?.closest('button, a')) return
        dragging.current = { x: event.clientX, y: event.clientY, moved: false }
      }}
      onPointerMove={(event) => {
        const rx = event.clientX / Math.max(1, innerWidth)
        const ry = event.clientY / Math.max(1, innerHeight)
        if (splashRef.current) {
          splashRef.current.style.setProperty('--mx', `${(rx * 100).toFixed(1)}%`)
          splashRef.current.style.setProperty('--my', `${(ry * 100).toFixed(1)}%`)
        }
        stageRef.current?.setPointer(rx, ry, true)
        if (dragging.current) {
          const dx = event.clientX - dragging.current.x
          const dy = event.clientY - dragging.current.y
          if (Math.hypot(dx, dy) > 3) dragging.current.moved = true
          stageRef.current?.nudgeOrbit(dx, dy)
          redraw.current()
          dragging.current.x = event.clientX
          dragging.current.y = event.clientY
        }
      }}
      onPointerUp={(event) => {
        const target = event.target as HTMLElement | null
        if (dragging.current && !dragging.current.moved && !target?.closest('button, a')) {
          stageRef.current?.pulse(
            event.clientX / Math.max(1, innerWidth),
            event.clientY / Math.max(1, innerHeight),
          )
        }
        dragging.current = null
      }}
      onPointerCancel={() => { dragging.current = null }}
      onPointerLeave={() => {
        dragging.current = null
        stageRef.current?.setPointer(0.7, 0.5, false)
      }}
    >
      <div className="splash-field" />
      <div className="splash-spotlight" aria-hidden="true" />
      <canvas className="splash-ascii-canvas" ref={canvasRef} aria-hidden="true" />
      <div className="splash-grain" aria-hidden="true" />

      <div className="splash-frame">
        <div className="splash-top">
          <div className="splash-brand-line">
            <SocioSimLogo size={32} playing />
            <div>
              <span>SocioSim</span>
              <small>计算政治经济学推演仪</small>
            </div>
          </div>
          <div className="splash-top-actions">
            <div className="splash-mode-group" role="group" aria-label="参数曲面形态">
              {FORMS.map(([id, label]) => {
                const active = form === id
                return (
                  <button
                    key={id}
                    type="button"
                    className="splash-mode-btn"
                    aria-pressed={active}
                    onClick={() => setForm(id)}
                  >
                    {active && (
                      <motion.span
                        layoutId="splash-form-pill"
                        className="splash-mode-bg"
                        transition={SPRING_SNAPPY}
                        aria-hidden="true"
                      />
                    )}
                    <span>{label}</span>
                  </button>
                )
              })}
            </div>
            <button
              type="button"
              className="splash-skip"
              aria-label={theme === 'daylight' ? '切换深色主题' : '切换浅色主题'}
              onClick={(event) => useSession.getState().setTheme(theme === 'daylight' ? 'obsidian' : 'daylight', event.currentTarget)}
            >
              {theme === 'daylight' ? <Sun size={14} aria-hidden /> : <Moon size={14} aria-hidden />}
            </button>
            <button type="button" onClick={() => enter(true)} className="splash-skip">
              跳过 <kbd>ESC</kbd>
            </button>
          </div>
        </div>

        <div className="splash-stage-body">
          <div className="splash-title" ref={titleRef}>
            <div className="splash-hero-emblem">
              <SocioSimLogo size={52} playing />
            </div>
            <h1 id="splash-title">SocioSim</h1>
            <p className="splash-subtitle">严格复式守恒的社会经济推演平台</p>
            <p className="splash-summary">
              在 Rust 固定点账本上，联立十二部门投入产出、五区空间物流、非线性相空间与中观信用传染网络。拖拽右侧流形可旋转观测视角。
            </p>
            <div className="splash-cta-row">
              <MagneticButton ref={enterButton} onClick={() => enter()} className="splash-enter">
                进入工作台 <CornerDownLeft size={16} aria-hidden />
              </MagneticButton>
            </div>
          </div>
        </div>

        <SplashDiagnostics />
      </div>
    </div>
  )
}
