import { useEffect, useMemo, useRef, useState } from 'react'
import { AlertTriangle, ArrowRight, RotateCcw, ShieldCheck } from 'lucide-react'
import { Badge, Banner, Button, Empty, Panel, Switch } from '../components/ui'
import StageLoader from '../components/StageLoader'
import { stream } from '../lib/api'
import { errorMessage, notify, useSession } from '../lib/store'
import type { MesoEvent, MesoMode, MesoProgress, MesoRequest, MesoResult, MesoSummary } from '../lib/types'
import { createContagionScene, mesoLayers } from './ContagionScene'
import './Contagion.css'

const modeLabels: Record<MesoMode, string> = {
  cash_only: '现金交易',
  trade_credit: '贸易信用',
  emergency_credit: '临时授信 (LOLR)',
}
const modes = Object.keys(modeLabels) as MesoMode[]
const phaseLabels: Record<string, string> = {
  opening: '建立网络', clearing: '逐期清算', comparison: '对照清算', complete: '已完成清算',
}

interface StreamProgress {
  sample: MesoProgress
  comparisons: number
}

function advanceProgress(previous: StreamProgress | undefined, sample: MesoProgress): StreamProgress {
  const newComparison = sample.phase === 'comparison' && sample.mode !== previous?.sample.mode
  return { sample, comparisons: (previous?.comparisons ?? 0) + Number(newComparison) }
}

function clearingProgress({ sample, comparisons }: StreamProgress) {
  if (sample.phase === 'complete') return 1
  const fraction = sample.ticks > 0 ? Math.max(0, Math.min(1, sample.tick / sample.ticks)) : 0
  return (comparisons + fraction) / modes.length
}

const fmtMoney = (raw: string) => {
  const n = Number(raw) / 1_000_000
  return Number.isFinite(n) ? n.toFixed(2) : raw
}

export default function Contagion() {
  const daylight = useSession(s => s.theme === 'daylight')
  const seed = useSession(s => s.snapshot?.world_seed ?? 42)
  const [mode, setMode] = useState<MesoMode>('trade_credit')
  const [severity, setSeverity] = useState(0.75)
  const [steps, setSteps] = useState(18)
  const [supplierId, setSupplierId] = useState('')
  const [useWorld, setUseWorld] = useState(false)
  const [result, setResult] = useState<MesoResult>()
  const [progress, setProgress] = useState<StreamProgress>()
  const [renderedResult, setRenderedResult] = useState<MesoResult>()
  const [running, setRunning] = useState(false)
  const [error, setError] = useState('')
  const [stepIdx, setStepIdx] = useState(0)
  const [selectedEventId, setSelectedEventId] = useState<string>('')
  const [selectedActorId, setSelectedActorId] = useState<string>('')
  const [webglUnavailable, setWebglUnavailable] = useState(false)

  const stageRef = useRef<HTMLDivElement>(null)
  const sceneRef = useRef<ReturnType<typeof createContagionScene> | null>(null)
  const requestRef = useRef<AbortController>(null)

  const runExperiment = async (nextMode = mode) => {
    if (requestRef.current) return
    const request = new AbortController()
    requestRef.current = request
    setRunning(true)
    setError('')
    setProgress(undefined)
    try {
      const payload: MesoRequest = {
        seed,
        shock_supplier_id: supplierId || undefined,
        shock_severity: severity,
        mode: nextMode,
        steps,
        compare_all_modes: true,
        use_world_context: useWorld,
      }
      const data = await stream('/api/meso/stream', payload, event => {
        if (event.event === 'progress') setProgress(previous => advanceProgress(previous, event.data))
      }, request.signal)
      setResult(data)
      setStepIdx(Math.max(0, data.snapshots.length - 1))
      const firstImpair = data.events.find((e: MesoEvent) => e.type === 'CreditTightened' || e.type === 'BankImpaired') ?? data.events[0]
      setSelectedEventId(firstImpair?.id ?? '')
      setSelectedActorId(firstImpair ? '' : data.shock.supplier_id ?? '')
    } catch (e: unknown) {
      if (request.signal.aborted) return
      const msg = errorMessage(e)
      setError(msg)
      notify(msg, 'error')
    } finally {
      requestRef.current = null
      if (!request.signal.aborted) setRunning(false)
    }
  }

  useEffect(() => () => requestRef.current?.abort(), [])
  useEffect(() => {
    if (!result && !running) void runExperiment('trade_credit')
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [seed])

  useEffect(() => {
    const host = stageRef.current
    if (!host || webglUnavailable) return
    let ctrl: ReturnType<typeof createContagionScene>
    try {
      ctrl = createContagionScene(host, (_m, id) => setSelectedActorId(id), () => setWebglUnavailable(true), setRenderedResult)
    } catch {
      setWebglUnavailable(true)
      return
    }
    sceneRef.current = ctrl
    return () => {
      ctrl.dispose()
      sceneRef.current = null
    }
  }, [webglUnavailable])

  const snapshot = useMemo(() => {
    if (!result?.snapshots.length) return undefined
    return result.snapshots[Math.min(stepIdx, result.snapshots.length - 1)]
  }, [result, stepIdx])
  const eventsById = useMemo(() => new Map(result?.events.map(event => [event.id, event])), [result])
  const currentStep = snapshot?.step ?? result?.steps ?? 0

  const trail = useMemo(() => {
    if (!result || !selectedEventId) return [] as MesoEvent[]
    const chain: MesoEvent[] = []
    let cur = eventsById.get(selectedEventId)
    const seen = new Set<string>()
    while (cur && !seen.has(cur.id)) {
      seen.add(cur.id)
      if (cur.step <= currentStep) chain.unshift(cur)
      cur = cur.parent_event_id ? eventsById.get(cur.parent_event_id) : undefined
    }
    return chain
  }, [result, eventsById, selectedEventId, currentStep])
  const selectedEvent = trail.at(-1)
  const actorId = selectedActorId || selectedEvent?.source

  useEffect(() => {
    if (!sceneRef.current || !result || !snapshot) return
    sceneRef.current.setDaylight(daylight)
    sceneRef.current.setFrames([{ result, snapshot, trail, actorId }])
  }, [result, snapshot, trail, actorId, daylight])

  const firms = useMemo(() => {
    const search = supplierId.toLowerCase()
    return result?.nodes.filter(n => n.type === 'firm' && (n.id.toLowerCase().includes(search) || n.label.includes(search))).slice(0, 32) ?? []
  }, [result, supplierId])
  const visibleEvents = useMemo(() => {
    if (!result) return []
    const curStep = snapshot?.step ?? result.steps
    const events: MesoEvent[] = []
    for (let i = result.events.length - 1; i >= 0 && events.length < 60; i--) {
      if (result.events[i].step <= curStep) events.push(result.events[i])
    }
    return events
  }, [result, snapshot])

  const selectedActor = result?.nodes.find(node => node.id === actorId)
  const sample = progress?.sample
  const awaitingFrame = Boolean(snapshot && result !== renderedResult)
  const stageLoading = running || awaitingFrame || (!result && !error)
  const stageTitle = sample?.phase === 'complete' || (!running && awaitingFrame) ? '绘制三层传染网络' : '推演双边传染'
  const stageDetail = sample
    ? `${phaseLabels[sample.phase] ?? sample.phase} · ${modeLabels[sample.mode]} · T${sample.tick}/${sample.ticks}`
    : '等待清算服务回报'

  return (
    <div className="contagion-workbench">
      <div className="contagion-controls">
        <Panel title="中观双边传染参数 · 路线 B">
          <div className="contagion-form">
            <div className="field">
              <span>结算与救助模式</span>
              <div className="contagion-mode-pills">
                {modes.map(m => (
                  <button
                    key={m}
                    type="button"
                    aria-pressed={mode === m}
                    disabled={running}
                    className={`contagion-pill${mode === m ? ' is-active' : ''}`}
                    onClick={() => {
                      setMode(m)
                      void runExperiment(m)
                    }}
                  >
                    {modeLabels[m]}
                  </button>
                ))}
              </div>
            </div>
            <label className="field">
              <span>断供关键供应商</span>
              <input type="search" list="contagion-suppliers" value={supplierId}
                placeholder={result?.shock.supplier_id ?? '默认关键枢纽'} disabled={running}
                onChange={e => setSupplierId(e.currentTarget.value)} />
              <datalist id="contagion-suppliers">{firms.map(f => <option key={f.id} value={f.id}>{f.label}</option>)}</datalist>
            </label>
            <label className="contagion-context">
              <Switch checked={useWorld} onCheckedChange={setUseWorld} disabled={running} />借用主世界的物理规则和冲击
            </label>
            {running && sample && <small className="contagion-progress">
              {sample.firms.toLocaleString()} 企业 · {sample.households.toLocaleString()} 家庭 · {sample.banks} 银行
            </small>}
            <label className="field">
              <span>产能冲击强度 {(severity * 100).toFixed(0)}%</span>
              <input
                type="range"
                min={0.1}
                max={0.95}
                step={0.05}
                value={severity}
                onChange={e => setSeverity(Number(e.target.value))}
              />
            </label>
            <label className="field">
              <span>推演期数 {steps} 期</span>
              <input
                type="range"
                min={6}
                max={36}
                step={2}
                value={steps}
                onChange={e => setSteps(Number(e.target.value))}
              />
            </label>
            <div className="contagion-actions">
              <Button variant="primary" disabled={running} onClick={() => void runExperiment(mode)}>
                {running ? '推演中...' : '运行双边传染'}
              </Button>
              <Button variant="ghost" onClick={() => sceneRef.current?.resetCamera()}>
                <RotateCcw size={14} /> 重置视角
              </Button>
            </div>
            {error && <Banner tone="error">{error}</Banner>}
          </div>
        </Panel>

        {result && (
          <Panel title="三模式对比 · 精确 i128 守恒">
            <div className="contagion-compare">
              {result.comparison.map((row: MesoSummary) => (
                <div key={row.mode} className={`contagion-compare-card${row.mode === mode ? ' is-active' : ''}`}>
                  <div className="contagion-compare-head">
                    <strong>{modeLabels[row.mode]}</strong>
                    <Badge tone={result.conservation.balanced ? 'positive' : 'negative'}>
                      {result.conservation.balanced ? 'i128 ≡ 0' : '失衡'}
                    </Badge>
                  </div>
                  <dl className="contagion-metrics">
                    <div><dt>总产出</dt><dd>{fmtMoney(row.production)}</dd></div>
                    <div><dt>未交付</dt><dd>{fmtMoney(row.unfilled_orders)}</dd></div>
                    <div><dt>违约注销</dt><dd>{fmtMoney(row.defaults)}</dd></div>
                    <div><dt>银行减值</dt><dd>{fmtMoney(row.bank_losses)}</dd></div>
                    <div><dt>缺现/破产</dt><dd>{row.illiquid_firms} / {row.insolvent_firms}</dd></div>
                  </dl>
                </div>
              ))}
            </div>
          </Panel>
        )}
      </div>

      <div className="contagion-stage-col">
        <Panel
          title="三层立体传染网络"
          action={
            <div className="contagion-layer-legend">
              {mesoLayers.map(l => (
                <span key={l.id} className="contagion-layer-tag">{l.name}</span>
              ))}
              {result && <Badge>{result.nodes.length.toLocaleString()} 个节点</Badge>}
              {result?.conservation.balanced && (
                <Badge tone="positive"><ShieldCheck size={12} /> 净金融资产 ≡ 0</Badge>
              )}
            </div>
          }
        >
          {webglUnavailable ? (
            <Empty>当前环境无法创建 Three.js WebGL 视图，请检查右侧事件溯源链。</Empty>
          ) : (
            <div ref={stageRef} className="contagion-canvas-host">
              {!result && error && <div className="contagion-stage-message"><Empty>推演未能完成。请重新运行双边传染。</Empty></div>}
              <StageLoader active={stageLoading} title={stageTitle} detail={stageDetail}
                progress={progress && clearingProgress(progress)} />
            </div>
          )}
          {selectedActor && <p className="contagion-actor"><strong>{selectedActor.label}</strong> · {selectedActor.id}</p>}

          {result && result.snapshots.length > 0 && (
            <div className="contagion-scrubber">
              <span>时间轴 T{snapshot?.step ?? 0} / T{result.steps}</span>
              <input
                type="range"
                min={0}
                aria-label="传染网络时间轴"
                max={result.snapshots.length - 1}
                value={stepIdx}
                onChange={e => setStepIdx(Number(e.target.value))}
              />
              <span className="tabular-nums">
                本步净差 {fmtMoney(snapshot?.conservation.net_financial_assets ?? '0')}
              </span>
            </div>
          )}
        </Panel>
      </div>

      <div className="contagion-inspector">
        <Panel title="因果溯源链 · 哪笔逾期引发收紧">
          {trail.length > 0 ? (
            <ol className="contagion-trail">
              {trail.map(ev => (
                <li key={ev.id} className={ev.id === selectedEvent?.id ? 'is-selected' : ''}>
                  <button type="button" onClick={() => { setSelectedEventId(ev.id); setSelectedActorId('') }}>
                    <span className="contagion-ev-step">T{ev.step}</span>
                    <span className="contagion-ev-type">{ev.type}</span>
                    <span className="contagion-ev-route">{ev.source} <ArrowRight size={11} /> {ev.target}</span>
                    <span className="contagion-ev-amt">{fmtMoney(ev.amount)}</span>
                  </button>
                </li>
              ))}
            </ol>
          ) : (
            <p className="contagion-quiet-empty">点击下方任意逾期或银行减值事件，在 3D 视图沿边回溯根因。</p>
          )}

          {selectedEvent && selectedEvent.postings.length > 0 && (
              <div className="contagion-voucher inspector-morph" key={selectedEvent.id}>
              <h4>复式分录凭证 · {selectedEvent.id}</h4>
              <p className="contagion-voucher-desc">{selectedEvent.description}</p>
              <ul>
                {selectedEvent.postings.map((p, idx) => (
                  <li key={`${p.node_id}-${p.account}-${idx}`}>
                    <span>{p.node_id} · {p.account}</span>
                    <span className="tabular-nums">{fmtMoney(p.amount)}</span>
                  </li>
                ))}
              </ul>
            </div>
          )}
        </Panel>

        <Panel title={`事件流水 (${visibleEvents.length})`}>
          {visibleEvents.length > 0 ? (
            <div className="contagion-events">
              {visibleEvents.map(ev => {
                const isAlert = ev.type === 'PaymentOverdue' || ev.type === 'BankImpaired' || ev.type === 'CreditTightened' || ev.type === 'InvoiceDefaulted'
                return (
                  <button
                    key={ev.id}
                    type="button"
                    className={`contagion-event-row${ev.id === selectedEvent?.id ? ' is-selected' : ''}${isAlert ? ' is-alert' : ''}`}
                    onClick={() => {
                      setSelectedEventId(ev.id)
                      setSelectedActorId('')
                    }}
                  >
                    <span>T{ev.step}</span>
                    <span>{isAlert && <AlertTriangle size={12} />} {ev.type}</span>
                    <span className="tabular-nums">{fmtMoney(ev.amount)}</span>
                  </button>
                )
              })}
            </div>
          ) : (
            <p className="contagion-quiet-empty">当前推演窗口暂无逾期或信用收紧事件。</p>
          )}
        </Panel>
      </div>
    </div>
  )
}
