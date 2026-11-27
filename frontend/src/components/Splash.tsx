import { useEffect, useRef, useState } from 'react'
import { ArrowDownRight, CornerDownLeft } from 'lucide-react'

import { useSession } from '../lib/store'
import { MagneticButton } from './MagneticButton'
import { createManifold } from './SplashManifold'

export function InstrumentMark() {
  return <svg className="instrument-mark" viewBox="0 0 40 40" aria-hidden="true" fill="none">
    <path d="M20 2v36M2 20h36" stroke="currentColor" opacity=".43" />
    <circle cx="20" cy="20" r="15" stroke="currentColor" opacity=".32" />
    <ellipse cx="20" cy="20" rx="14" ry="6" transform="rotate(-30 20 20)" stroke="currentColor" />
    <ellipse cx="20" cy="20" rx="14" ry="6" transform="rotate(30 20 20)" stroke="currentColor" opacity=".7" />
    <circle cx="20" cy="20" r="2" fill="currentColor" />
  </svg>
}

export function shouldShowSplash() {
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) return false
  try { return sessionStorage.getItem('sociosim-m3-entered') !== '1' } catch { return true }
}

function SplashDiagnostics() {
  const snapshot = useSession(state => state.snapshot)
  const failed = useSession(state => Boolean(state.connectionError))
  const ledger = snapshot?.ledger
  const balanced = ledger?.exact_conservation_ok && ledger.net_financial_assets_raw === '0'
  return <div className="splash-foot splash-diagnostics" role="status" aria-label="启动诊断">
    {snapshot ? <>
      <span data-balanced={Boolean(balanced)}>{balanced ? 'SFC ≡ 0_i128' : `SFC Δ ${ledger?.net_financial_assets_raw}_i128`}</span>
      <span>KLEMS {snapshot.a_matrix.length}×{snapshot.a_matrix[0]?.length ?? 0}</span>
      <span>{snapshot.regions.length} Regions</span>
      <span>Seed #{snapshot.world_seed}</span>
    </> : <span>{failed ? '连接中断 · 等待重试' : '正在读取 Rust 世界快照…'}</span>}
  </div>
}

export function Splash({ onEnter }: { onEnter: () => void }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const fallback = useRef<SVGSVGElement>(null)
  const enterButton = useRef<HTMLButtonElement>(null)
  const pointer = useRef({ x: 0, y: 0 })
  const orientation = useRef({ x: 0, y: 0 })
  const closing = useRef(false)
  const render = useRef<ReturnType<typeof createManifold>>(null)
  const [gpu, setGpu] = useState(false)
  const [leaving, setLeaving] = useState(false)

  function enter(skip = false) {
    if (closing.current) {
      if (skip) onEnter()
      return
    }
    try { sessionStorage.setItem('sociosim-m3-entered', '1') } catch { /* Session storage is optional. */ }
    if (skip || matchMedia('(prefers-reduced-motion: reduce)').matches) {
      onEnter()
      return
    }
    closing.current = true
    setLeaving(true)
  }

  useEffect(() => {
    enterButton.current?.focus({ preventScroll: true })
    const preference = matchMedia('(prefers-reduced-motion: reduce)')
    const onPreference = () => { if (preference.matches) onEnter() }
    preference.addEventListener('change', onPreference)
    return () => preference.removeEventListener('change', onPreference)
  }, [onEnter])

  useEffect(() => {
    const element = canvas.current
    if (!element) return
    const paint = getComputedStyle(element).getPropertyValue('--splash-rgb').trim()
    const scene = createManifold(element, paint)
    render.current = scene
    setGpu(Boolean(scene))
    const lost = (event: Event) => {
      event.preventDefault()
      render.current = null
      setGpu(false)
    }
    element.addEventListener('webglcontextlost', lost)
    return () => {
      element.removeEventListener('webglcontextlost', lost)
      scene?.dispose()
      render.current = null
    }
  }, [])

  useEffect(() => {
    const element = canvas.current
    const scene = render.current
    const target = document.querySelector('.brand .instrument-mark')
    if (!element || !scene) {
      if (!leaving) return
      const mark = target?.getBoundingClientRect()
      const drawing = fallback.current
      if (mark && drawing) {
        const bounds = drawing.getBoundingClientRect()
        drawing.style.setProperty('--dock-x', (mark.left - bounds.left + (mark.width - bounds.width) / 2) + 'px')
        drawing.style.setProperty('--dock-y', (mark.top - bounds.top + (mark.height - bounds.height) / 2) + 'px')
        drawing.style.setProperty('--dock-scale', String(mark.width / bounds.width))
        drawing.dataset.docking = 'true'
      }
      const timer = window.setTimeout(onEnter, 440)
      return () => window.clearTimeout(timer)
    }
    const size = { width: element.clientWidth, height: element.clientHeight }
    const observer = new ResizeObserver(([entry]) => {
      size.width = entry.contentRect.width
      size.height = entry.contentRect.height
    })
    observer.observe(element)
    let frame = 0
    let started: number | undefined
    const draw = (time: number) => {
      started ??= time
      const progress = leaving ? Math.min(1, (time - started) / 620) : 0
      const tilt = orientation.current
      tilt.x += (pointer.current.x - tilt.x) * .05
      tilt.y += (pointer.current.y - tilt.y) * .05
      if (size.width && size.height) scene.draw(size.width, size.height, time, tilt, progress, leaving ? target?.getBoundingClientRect() : undefined)
      if (progress === 1) onEnter()
      else frame = requestAnimationFrame(draw)
    }
    frame = requestAnimationFrame(draw)
    return () => {
      observer.disconnect()
      cancelAnimationFrame(frame)
    }
  }, [gpu, leaving, onEnter])

  return <div className="splash" data-leaving={leaving} role="dialog" aria-modal="true" aria-labelledby="splash-title"
    onKeyDown={event => {
      if (event.key === 'Escape') { event.preventDefault(); enter(true) }
      if (event.key === 'Tab' && event.shiftKey && document.activeElement === enterButton.current) {
        event.preventDefault()
        event.currentTarget.querySelector<HTMLButtonElement>('.splash-skip')?.focus()
      } else if (event.key === 'Tab' && !event.shiftKey && document.activeElement?.classList.contains('splash-skip')) {
        event.preventDefault()
        enterButton.current?.focus()
      }
    }}
    onPointerMove={event => { pointer.current = { x: event.clientX / innerWidth - .5, y: event.clientY / innerHeight - .5 } }}
    onPointerLeave={() => { pointer.current = { x: 0, y: 0 } }}>
    <div className="splash-field" />
    <canvas className="splash-manifold" ref={canvas} data-renderer={gpu ? 'webgl2' : 'svg'} aria-hidden="true" />
    {!gpu && <svg ref={fallback} className="splash-fallback" viewBox="0 0 240 240" fill="none" aria-hidden="true">
      <g stroke="currentColor">
        {Array.from({ length: 18 }, (_, index) => <ellipse key={index} cx="120" cy="120" rx="118" ry={34 + index * 2} transform={`rotate(${index * 10} 120 120)`} opacity={index % 3 === 0 ? .64 : .24} />)}
      </g>
    </svg>}
    <div className="splash-frame">
      <div className="splash-top"><InstrumentMark /><span>SOCIOSIM / 社会经济模拟</span><button onClick={() => enter(true)} className="splash-skip">跳过 <kbd>ESC</kbd></button></div>
      <div className="splash-title">
        <span>计算政治经济学</span>
        <h1 id="splash-title">SocioSim<span>.</span></h1>
        <p>社会经济推演平台</p>
        <MagneticButton ref={enterButton} onClick={() => enter()} className="splash-enter">进入工作台 <CornerDownLeft size={18} aria-hidden /></MagneticButton>
      </div>
      <div className="splash-annotation" aria-hidden="true"><ArrowDownRight size={14} /> 参数曲面 · (u, v)</div>
      <SplashDiagnostics />
    </div>
  </div>
}
