import { useEffect, useRef, useState } from 'react'
import { Box, Crosshair } from 'lucide-react'
import { Button } from '../components/ui'
import StageLoader from '../components/StageLoader'
import { useSession } from '../lib/store'
import type { ChaosResult } from '../lib/types'
import { stateNames } from './ChaosConfig'
import { createPhaseScene } from './ChaosPhaseScene'
import type { PhaseSignal, PhaseView } from './ChaosPhaseScene'

const axes = ['X', 'Y', 'Z'] as const
const modes: { id: PhaseView; label: string }[] = [
  { id: 'perspective', label: 'Perspective' }, { id: 'xy', label: 'XY' },
  { id: 'xz', label: 'XZ' }, { id: 'yz', label: 'YZ' },
]
const emptyOrbit: ChaosResult['trajectory'] = []

function phaseSignal(result?: ChaosResult): PhaseSignal {
  if (result?.regime === 'divergent_breakdown') return 'breakdown'
  return (result?.lyapunov_lambda ?? 0) > 0 ? 'unstable' : 'bounded'
}

export default function ChaosTrajectory({ result, running }: { result?: ChaosResult; running: boolean }) {
  const host = useRef<HTMLDivElement>(null)
  const scene = useRef<ReturnType<typeof createPhaseScene>>(null)
  const daylight = useSession(state => state.theme === 'daylight')
  const [unavailable, setUnavailable] = useState(false)
  const [renderedTrajectory, setRenderedTrajectory] = useState<ChaosResult['trajectory']>()
  const [view, setView] = useState<PhaseView>('perspective')
  const [cursor, setCursor] = useState<{ result?: ChaosResult; pin?: number; hover?: number }>({})
  const trajectory = result?.trajectory ?? emptyOrbit
  const awaitingFrame = trajectory.length > 0 && renderedTrajectory !== trajectory
  const basin = result?.basin ?? undefined
  const current = cursor.result === result ? cursor : {}
  const inspected = current.hover ?? current.pin
  const step = inspected ?? 0
  const sample = trajectory[step]
  const signal = phaseSignal(result)
  const nextPick = useRef<(index?: number, pin?: boolean) => void>(() => undefined)
  const palette = useRef(daylight)

  useEffect(() => {
    nextPick.current = (index, pin) => setCursor(previous => {
      const pinned = previous.result === result ? previous.pin : undefined
      return pin && index !== undefined
        ? { result, pin: index }
        : { result, pin: pinned, hover: index }
    })
  }, [result])

  useEffect(() => {
    const node = host.current
    if (!node) return
    let instrument: ReturnType<typeof createPhaseScene>
    try {
      instrument = createPhaseScene(node, (index, pin) => nextPick.current(index, pin), setUnavailable)
    } catch {
      setUnavailable(true)
      return
    }
    scene.current = instrument
    if (!instrument) {
      setUnavailable(true)
      return
    }
    return () => {
      instrument.dispose()
      scene.current = null
    }
  }, [])

  useEffect(() => {
    palette.current = daylight
    scene.current?.setPalette(daylight)
  }, [daylight])

  useEffect(() => {
    scene.current?.setSamples(trajectory, signal, palette.current, basin, () => setRenderedTrajectory(trajectory))
  }, [basin, signal, trajectory])

  useEffect(() => {
    scene.current?.setCursor(sample ? step : undefined, inspected !== undefined)
  }, [sample, step, inspected])

  function selectView(mode: PhaseView) {
    setView(mode)
    scene.current?.setView(mode)
  }

  return <figure className="phase-instrument" data-signal={signal} aria-label="三维相空间仪">
    <div className="phase-header">
      <span><Box size={15} aria-hidden /> 三维相空间</span>
      <div className="phase-camera" role="group" aria-label="相空间视角">
        {modes.map(mode => <Button key={mode.id} variant="ghost" disabled={unavailable}
          aria-pressed={mode.id === view} onClick={() => selectView(mode.id)}>
          {mode.label}
        </Button>)}
      </div>
    </div>
    <div className="phase-viewport" ref={host} aria-label="相轨迹绘图区，拖动旋转，滚轮缩放，点击固定采样点">
      {axes.map(axis => <span key={axis} className="chaos-axis-marker" hidden={unavailable} aria-hidden>{axis}</span>)}
      <div className="phase-viewport-edge" aria-hidden />
      {unavailable ? <p className="phase-empty">WebGL 绘图不可用。{sample && '使用步进尺读取实验坐标。'}</p>
        : !running && !sample && <p className="phase-empty">{result ? '本次实验未产生可绘制的状态' : '运行实验以记录状态轨迹'}</p>}
      <StageLoader active={!unavailable && (running || awaitingFrame)}
        title={running ? '记录状态轨迹' : '绘制三维相轨迹'} />
    </div>
    {basin && !unavailable && <div className="phase-basin-legend" aria-label="XZ 底图图例">
      <strong>XZ 相空间 · {basin.width} × {basin.height}</strong>
      <span data-sign="negative">λ &lt; 0</span><span data-sign="zero">λ ≈ 0</span><span data-sign="positive">λ &gt; 0</span>
      <small>{basin.backend === 'wgpu' ? 'GPU · wgpu' : 'CPU · Rayon'}</small>
    </div>}
    {sample && <>
      <div className="phase-scrubber">
        <label htmlFor="chaos-phase-index"><Crosshair size={13} aria-hidden /> 步进尺</label>
        <input id="chaos-phase-index" type="range" min={1} max={trajectory.length} step={1}
          value={step + 1} disabled={trajectory.length < 2}
          aria-valuetext={`t = ${step + 1} / ${trajectory.length}`}
          onChange={event => setCursor({ result, pin: event.currentTarget.valueAsNumber - 1 })} />
        <output htmlFor="chaos-phase-index">t = {step + 1} / {trajectory.length}</output>
      </div>
      <dl className="phase-state" aria-label="后端状态坐标">
        {axes.map((axis, index) => {
          const key = result!.state_labels[index]
          return <div key={axis}>
            <dt><b>{axis}</b>{stateNames[key] ?? key}</dt>
            <dd title={String(sample[index])}>{String(sample[index])}</dd>
          </div>
        })}
      </dl>
    </>}
    <figcaption className="phase-caption">
      {signal !== 'bounded' && <span className="phase-instability">
        {signal === 'breakdown' ? '终点 · 积分中断' : 'λ > 0 · 对初态敏感'}
      </span>}
      <span>逐轴归一化绘制，读数保留返回的原始坐标。</span>
      {sample && <span>箭长表示每步在图中的位移，落线标出 XZ 投影。</span>}
    </figcaption>
  </figure>
}
