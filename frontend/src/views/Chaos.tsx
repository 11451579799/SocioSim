import { useCallback, useEffect, useRef, useState } from 'react'
import { use } from 'echarts/core'
import { HeatmapChart, LineChart, ScatterChart } from 'echarts/charts'
import { VisualMapComponent } from 'echarts/components'
import EChart from '../components/EChart'
import { Badge, Banner, Button, Empty, Panel, Switch } from '../components/ui'
import { ApiError, post } from '../lib/api'
import { useChartColors } from '../lib/chart-colors'
import { errorMessage, mutate, query, useSession } from '../lib/store'
import type { ChaosRequest, WorldPhysics } from '../lib/types'
import { coefficientGroups, models, regimes, stateNames } from './ChaosConfig'
import type { Model } from './ChaosConfig'
import ChaosTrajectory from './ChaosTrajectory'
import './Chaos.css'

use([HeatmapChart, LineChart, ScatterChart, VisualMapComponent])

const regimeNames: Record<string, string> = {
  convergent_fixed_point: '收敛至不动点',
  limit_cycle: '极限环',
  chaotic_attractor: '混沌吸引子',
  divergent_breakdown: '发散失稳',
  observed_trajectory: '宏观推演轨迹',
}

type Result = Awaited<ReturnType<typeof query<'/api/chaos/run'>>>

function PhysicsEditor() {
  const snapshot = useSession((state) => state.snapshot)
  const busy = useSession((state) => state.busy > 0)
  const [draft, setDraft] = useState<{ base: string; value: WorldPhysics }>()
  const [problem, setProblem] = useState<{ conflict: boolean; message: string }>()
  if (!snapshot) return <Empty>等待世界快照</Empty>

  const current = snapshot.world_physics
  const base = JSON.stringify(current)
  const physics = draft?.base === base ? draft.value : current
  const insuranceRate = physics.unemployment_insurance_replacement_rate
  const assetBasedCredit = physics.asset_based_payroll_credit ?? false
  const inventoryAdvance = physics.payroll_inventory_advance_rate ?? 0.65
  const loanMaturityMonths = physics.payroll_loan_maturity_months ?? 0
  const creditRefinancing = physics.credit_refinancing ?? null
  const creditReference = physics.firm_credit_to_gdp_limit ?? 0
  const dirty = JSON.stringify(physics) !== base
  const schools = snapshot.economic_schools ?? []
  const activeSchool = schools.find(school => school.id === snapshot.active_economic_school)

  const draftWarnings: string[] = []
  if (physics.price_regime === 'labor_value_anchored' && physics.labor_value_weight === 0) {
    draftWarnings.push('labor_value_weight 为 0，劳动价值锚定将不会生效。')
  }
  if (physics.monetary_policy_rule === 'taylor1993' && physics.nominal_anchor === 'price_level_target') {
    draftWarnings.push('Taylor 1993 规则会覆盖价格水平目标名义锚。')
  }
  if ((physics.monetary_policy_rule === 'taylor1993' || physics.nominal_anchor === 'inflation_target' || physics.nominal_anchor === 'price_level_target')
    && (physics.interest_rate_closure ?? 'policy_exogenous') !== 'policy_exogenous') {
    draftWarnings.push('当前货币政策规则或名义锚会覆盖利率闭合方式。')
  }
  const combinedWarnings = Array.from(new Set([...draftWarnings, ...(dirty ? [] : (snapshot.physics_warnings ?? []))]))

  function patch(updates: Partial<WorldPhysics>) {
    setProblem(undefined)
    setDraft((previous) => ({ base, value: { ...(previous?.base === base ? previous.value : current), ...updates } }))
  }

  function edit<K extends keyof WorldPhysics>(key: K, value: WorldPhysics[K]) {
    patch({ [key]: value } as Partial<WorldPhysics>)
  }

  async function submit(operation: () => Promise<unknown>) {
    setProblem(undefined)
    try {
      await operation()
      setDraft(undefined)
    } catch (error) {
      setProblem({ conflict: error instanceof ApiError && error.status === 400, message: errorMessage(error) })
    }
  }

  return <Panel title="世界物理" subtitle="调整价格、工资、信贷与生产如何响应。" className="chaos-physics">
    <div className="chaos-stack">
      {schools.length > 0 && <label className="chaos-field">
        经济学派闭合
        <select value={activeSchool?.id ?? ''} disabled={busy} onChange={event => {
          const school = event.currentTarget.value
          if (school) void submit(() => mutate('/api/physics/school', { school }))
        }}>
          <option value="" disabled>自定义闭合</option>
          {schools.map(school => <option key={school.id} value={school.id}>{school.label_zh}</option>)}
        </select>
        {activeSchool
          ? <small>{activeSchool.mechanism_zh}（仅切换核心理论闭合方程，保留当前结算与匹配等现实模块。）</small>
          : <small>当前为自定义方程组合；可从上方选择规范学派闭合，或在下方逐项调整。</small>}
      </label>}
      <form className="chaos-stack" onSubmit={(event) => {
        event.preventDefault()
        void submit(() => mutate('/api/physics', { physics }, { quiet: true }))
      }}>
        <fieldset disabled={busy}>
          <legend>定价、结算与社会保障规则</legend>
          {regimes.map(([key, label, options, fallback]) => <label className="chaos-field" key={key}>
            {label}
            <select value={physics[key] ?? fallback} onChange={(event) => edit(key, event.currentTarget.value as WorldPhysics[typeof key])}>
              {options.map(([value, name]) => <option key={value} value={value}>{name}</option>)}
            </select>
          </label>)}
          <label className="chaos-field">
            失业保险
            <select value={insuranceRate == null ? 'legacy' : 'replacement_rate'} onChange={(event) => {
              edit('unemployment_insurance_replacement_rate', event.currentTarget.value === 'legacy' ? null : 0)
            }}>
              <option value="legacy">沿用 GDP 比例福利</option>
              <option value="replacement_rate">按工资替代率发放</option>
            </select>
          </label>
          {insuranceRate != null && <label className="chaos-field">
            <span className="chaos-inline">失业保险替代率（0 为零给付）<output>{insuranceRate.toFixed(2)}</output></span>
            <input type="range" min={0} max={1} step={0.01} value={insuranceRate}
              onChange={(event) => edit('unemployment_insurance_replacement_rate', event.currentTarget.valueAsNumber)} />
          </label>}
        </fieldset>
        <fieldset id="chaos-credit-rules" tabIndex={-1} disabled={busy}>
          <legend>银行工资授信</legend>
          <div className="chaos-inline">
            <label htmlFor="chaos-asset-payroll-credit">按合格资产与银行资本授信</label>
            <Switch id="chaos-asset-payroll-credit" checked={assetBasedCredit}
              onCheckedChange={(checked) => {
                if (checked) {
                  edit('asset_based_payroll_credit', true)
                } else {
                  patch({
                    asset_based_payroll_credit: false,
                    payroll_loan_maturity_months: 0,
                    credit_refinancing: null,
                  })
                }
              }} />
          </div>
          <div className="chaos-inline">
            <label htmlFor="chaos-revolving-payroll-credit">先还本，再核定续贷</label>
            <Switch id="chaos-revolving-payroll-credit" checked={physics.revolving_payroll_credit ?? false}
              onCheckedChange={(checked) => edit('revolving_payroll_credit', checked)} />
          </div>
          {assetBasedCredit && <label className="chaos-field">
            <span className="chaos-inline">存货预付率<output>{(inventoryAdvance * 100).toFixed(1)}%</output></span>
            <input type="range" min={0} max={0.65} step={0.005} value={inventoryAdvance}
              onChange={(event) => edit('payroll_inventory_advance_rate', event.currentTarget.valueAsNumber)} />
          </label>}
          {assetBasedCredit && <label className="chaos-field">
            <span className="chaos-inline">工资贷款期限<output>{loanMaturityMonths} 月</output></span>
            <input type="range" min={0} max={120} step={1} value={loanMaturityMonths}
              onChange={(event) => {
                const months = Math.round(event.currentTarget.valueAsNumber)
                if (months === 0) {
                  patch({ payroll_loan_maturity_months: 0, credit_refinancing: null })
                } else {
                  edit('payroll_loan_maturity_months', months)
                }
              }} />
          </label>}
          {assetBasedCredit && loanMaturityMonths > 0 && <>
            <div className="chaos-inline">
              <label htmlFor="chaos-credit-refinancing">到期续贷与逾期核销政策</label>
              <Switch id="chaos-credit-refinancing" checked={creditRefinancing != null}
                onCheckedChange={(checked) => edit('credit_refinancing', checked ? { panic_collateral_haircut: 0.35, overdue_writeoff_months: 3 } : null)} />
            </div>
            {creditRefinancing && <>
              <label className="chaos-field">
                <span className="chaos-inline">恐慌期抵押品折扣率<output>{(creditRefinancing.panic_collateral_haircut * 100).toFixed(0)}%</output></span>
                <input type="range" min={0} max={1} step={0.01} value={creditRefinancing.panic_collateral_haircut}
                  onChange={(event) => edit('credit_refinancing', { ...creditRefinancing, panic_collateral_haircut: event.currentTarget.valueAsNumber })} />
              </label>
              <label className="chaos-field">
                <span className="chaos-inline">逾期核销宽限期<output>{creditRefinancing.overdue_writeoff_months} 月</output></span>
                <input type="range" min={1} max={24} step={1} value={creditRefinancing.overdue_writeoff_months}
                  onChange={(event) => edit('credit_refinancing', { ...creditRefinancing, overdue_writeoff_months: Math.round(event.currentTarget.valueAsNumber) })} />
              </label>
            </>}
          </>}
          <label className="chaos-field">
            <span className="chaos-inline">
              {assetBasedCredit ? '资本缓冲的信贷／年化 GDP 参考值' : '企业信贷／年化 GDP 存量上限'}
              <output>{creditReference.toFixed(2)} 倍</output>
            </span>
            <input type="range" min={physics.startup_credit_wage_transition ? 0.01 : 0} max={10} step={0.01} value={creditReference}
              onChange={(event) => edit('firm_credit_to_gdp_limit', event.currentTarget.valueAsNumber)} />
            <small>{physics.startup_credit_wage_transition ? '该值为启动过渡结束后的长期值。' : '设为 0 关闭此参考值或上限。'}</small>
          </label>
        </fieldset>
        {coefficientGroups.map(([title, coefficients]) => <fieldset key={title} disabled={busy}>
          <legend>{title}</legend>
          {coefficients.map(([key, label, max, fallback = 0, step = max >= 5 ? 0.1 : 0.01, min = 0]) => {
            const value = physics[key] ?? fallback
            return <label className="chaos-field" key={key}>
              <span className="chaos-inline">{label}<output>{value.toFixed(step === .001 ? 3 : 2)}</output></span>
              <input type="range" min={min} max={max} step={step} value={value}
                onChange={(event) => edit(key, event.currentTarget.valueAsNumber)} />
            </label>
          })}
        </fieldset>)}
        {problem && <Banner>{problem.conflict ? '物理规则冲突（HTTP 400） · ' : ''}{problem.message}</Banner>}
        {combinedWarnings.length > 0 && <Banner tone="warning">
          <ul>{combinedWarnings.map((warning, index) => <li key={index}>{warning}</li>)}</ul>
        </Banner>}
        <Button variant="primary" type="submit" disabled={busy || !dirty}>应用物理规则</Button>
      </form>
    </div>
  </Panel>
}

function InstitutionsEditor() {
  const snapshot = useSession(state => state.snapshot)
  const busy = useSession(state => state.busy > 0)
  const current = snapshot?.institutions?.collective_rent_sharing ?? 0
  const [draft, setDraft] = useState<{ base: number; value: number }>()
  const value = draft?.base === current ? draft.value : current

  return <Panel title="分配制度" subtitle="共同议价分红取决于职场民主程度、当期利润与可用现金。">
    <form className="chaos-stack" onSubmit={event => {
      event.preventDefault()
      void mutate('/api/institutions', { institutions: { collective_rent_sharing: value } })
        .then(() => setDraft(undefined)).catch(() => undefined)
    }}>
      <label className="chaos-field">
        <span className="chaos-inline">职工分享所有者分红上限 <output>{Math.round(value * 100)}%</output></span>
        <input type="range" min={0} max={1} step={.01} value={value} disabled={busy}
          onChange={event => setDraft({ base: current, value: event.currentTarget.valueAsNumber })} />
      </label>
      <Button type="submit" disabled={busy || value === current}>应用分配制度</Button>
    </form>
  </Panel>
}

function Bifurcation({ result, parameter }: { result: Result; parameter: string }) {
  const colors = useChartColors()
  const envelope = (key: 'min' | 'max') => result.bifurcation.map((point) => [point.parameter, point[key]])
  const axis = { type: 'value', nameLocation: 'middle', nameGap: 30, axisLabel: { color: colors.muted },
    splitLine: { lineStyle: { color: colors.grid } } }
  return <EChart label={`${parameter}分岔图`} height={300} option={{
    tooltip: { trigger: 'item' },
    legend: { data: ['尾部样本', '最小值', '最大值'], textStyle: { color: colors.muted } },
    grid: { top: 42, bottom: 50, left: 70, right: 22 },
    xAxis: { ...axis, name: parameter, scale: true },
    yAxis: { ...axis, name: stateNames[result.state_labels[0]] ?? result.state_labels[0], nameGap: 48, scale: true },
    series: [
      { type: 'scatter', name: '尾部样本', symbolSize: 3, itemStyle: { color: colors.accent, opacity: 0.6 },
        data: result.bifurcation.flatMap((point) => point.samples.map((sample) => [point.parameter, sample])) },
      { type: 'line', name: '最小值', showSymbol: false, connectNulls: false, data: envelope('min'),
        itemStyle: { color: colors.blue } },
      { type: 'line', name: '最大值', showSymbol: false, connectNulls: false, data: envelope('max'),
        itemStyle: { color: colors.violet } },
    ],
  }} />
}

function StabilityMap({ result, xLabel, yLabel }: { result: Result; xLabel: string; yLabel: string }) {
  const colors = useChartColors()
  const xs = [...new Set(result.bifurcation.map(point => point.parameter))]
  const ys = [...new Set(result.bifurcation.flatMap(point => point.parameter_y === undefined ? [] : [point.parameter_y]))]
  const xIndex = new Map(xs.map((value, index) => [value, index]))
  const yIndex = new Map(ys.map((value, index) => [value, index]))
  const values = result.bifurcation.flatMap(point => point.parameter_y !== undefined && typeof point.lyapunov_lambda === 'number'
    ? [[xIndex.get(point.parameter), yIndex.get(point.parameter_y), point.lyapunov_lambda]] : [])
  return <EChart label="二维最大 Lyapunov 指数热图" height={370} option={{
    animation: false,
    grid: { top: 14, bottom: 75, left: 70, right: 14 },
    tooltip: { trigger: 'item', renderMode: 'richText', formatter: ({ value: [x, y, lambda] }: { value: number[] }) =>
      `${xLabel} ${xs[x].toPrecision(4)}\n${yLabel} ${ys[y].toPrecision(4)}\nλ ${lambda.toPrecision(4)}` },
    xAxis: { type: 'category', name: xLabel, nameLocation: 'middle', nameGap: 26, data: xs.map(value => value.toPrecision(3)),
      axisLabel: { interval: Math.max(0, Math.floor(xs.length / 5) - 1) } },
    yAxis: { type: 'category', name: yLabel, nameLocation: 'middle', nameGap: 45, data: ys.map(value => value.toPrecision(3)),
      axisLabel: { interval: Math.max(0, Math.floor(ys.length / 5) - 1) } },
    visualMap: { min: -.5, max: .5, precision: 2, orient: 'horizontal', left: 'center', bottom: 1,
      inRange: { color: [colors.blue, colors.background, colors.accent] }, text: ['λ > 0', 'λ < 0'], textStyle: { color: colors.muted } },
    series: [{ id: 'stability', type: 'heatmap', progressive: 5000, data: values }],
  }} />
}

function Experiment() {
  const [model, setModel] = useState<Model>('keen_goodwin_minsky')
  const physicsKey = useSession(state => JSON.stringify(state.snapshot?.world_physics) ?? '')
  const seed = useSession(state => state.snapshot?.world_seed)
  const context = `${seed}:${model}:${physicsKey}`
  const [custom, setCustom] = useState<{ context: string; values: Record<string, number> }>()
  const overrides = custom?.context === context ? custom.values : {}
  const [defaults, setDefaults] = useState<{ context: string; values: Record<string, number> }>()
  const [steps, setSteps] = useState(2048)
  const [showBasin, setShowBasin] = useState(true)
  const [sweep, setSweep] = useState(false)
  const [parameter, setParameter] = useState<string>(models[model].sweep)
  const [range, setRange] = useState<[number, number]>()
  const [points, setPoints] = useState(48)
  const [dense, setDense] = useState(false)
  const [yParameter, setYParameter] = useState('')
  const [yPoints, setYPoints] = useState(224)
  const [running, setRunning] = useState(false)
  const [problem, setProblem] = useState('')
  const [finished, setFinished] = useState<{ result: Result; parameter: string; yLabel?: string; model: Model; steps: number; context: string }>()
  const request = useRef<AbortController>(null)
  const completed = finished?.context === context ? finished : undefined
  const config = models[model]
  const live = model === 'live_world'
  const selected = config.params.find(([key]) => key === parameter) ?? config.params[0]
  const yOptions = config.params.filter(([key]) => key !== parameter)
  const ySelected = yOptions.find(([key]) => key === yParameter) ?? yOptions[0]
  const start = range?.[0] ?? selected?.[3] ?? 0
  const end = range?.[1] ?? selected?.[4] ?? 1
  const defaultSteps = live ? 48 : 2048

  const execute = useCallback(async (input: ChaosRequest, context: string, parameter: string, preview = false, yLabel?: string) => {
    request.current?.abort()
    const controller = new AbortController()
    request.current = controller
    setRunning(true)
    setProblem('')
    try {
      const result = await post('/api/chaos/run', input, controller.signal)
      if (controller.signal.aborted) return
      setFinished({ result, parameter, yLabel, model: input.model, steps: input.steps ?? 0, context })
      if (preview && result.resolved_params) setDefaults({ context, values: result.resolved_params })
    } catch (error) {
      if (!controller.signal.aborted) setProblem(errorMessage(error))
    } finally {
      if (request.current === controller && !controller.signal.aborted) {
        request.current = null
        setRunning(false)
      }
    }
  }, [])

  useEffect(() => {
    if (!physicsKey) return
    void execute({ model, steps: defaultSteps, basin: model !== 'live_world' }, context, '', true)
    return () => { request.current?.abort() }
  }, [context, defaultSteps, execute, model, physicsKey])

  function run() {
    if (sweep && selected && start >= end) {
      setProblem('扫描下限必须小于上限。')
      return
    }
    if (sweep && dense && ySelected && steps * points * yPoints > 160_000_000) {
      setProblem('二维扫描的总积分步数须在 1.6 亿以内，请减少采样点或仿真步数。')
      return
    }
    const input = { model, steps, params: live ? undefined : overrides, basin: !live && showBasin }
    const ySweep = sweep && dense && ySelected
      ? { sweep_y_param: ySelected[0], sweep_y_min: ySelected[3], sweep_y_max: ySelected[4], sweep_y_steps: yPoints }
      : {}
    void execute(sweep && selected
      ? { ...input, sweep_param: parameter, sweep_min: start, sweep_max: end, sweep_steps: points, ...ySweep }
      : input, context, selected?.[1] ?? '', false, dense ? ySelected?.[1] : undefined)
  }

  return <Panel title="混沌实验" className="chaos-experiment">
    <div className="chaos-stack">
      <form className="chaos-configure" onSubmit={(event) => { event.preventDefault(); void run() }}>
        <fieldset>
          <legend>模型与积分</legend>
          <div className="chaos-fields">
            <label className="chaos-field">模型
              <select value={model} onChange={(event) => {
                const next = event.currentTarget.value as Model
                setModel(next)
                setCustom(undefined)
                setSteps(next === 'live_world' ? 48 : 2048)
                setParameter(models[next].sweep)
                setRange(undefined)
              }}>
                {Object.entries(models).map(([key, value]) => <option value={key} key={key}>{value.name}</option>)}
              </select>
            </label>
            <label className="chaos-field">仿真步数
              <input type="number" min={live ? 1 : 32} max={live ? 2400 : 20000} step={1} required value={Number.isNaN(steps) ? '' : steps}
                onChange={(event) => setSteps(event.currentTarget.valueAsNumber)} />
            </label>
          </div>
          <p className="chaos-model-description">{config.description}</p>
          {!live && <div className="chaos-inline">
            <label htmlFor="chaos-phase-basin">计算 XZ 稳定性底图</label>
            <Switch id="chaos-phase-basin" checked={showBasin} disabled={running} onCheckedChange={setShowBasin} />
          </div>}
          {!live && <details>
            <summary>模型参数</summary>
            <p className="chaos-model-description">默认参数随当前世界物理变化。手动调整仅用于本次实验。</p>
            <div className="chaos-fields">
              {config.params.map(([key, label, initial, min, max]) => {
                const inferred = defaults?.context === context ? defaults.values[key] ?? initial : initial
                return <label className="chaos-field" key={key}>
                {label}
                <input type="number" step="any" min={Math.min(inferred, min)} max={Math.max(inferred, max)} required
                  value={Number.isNaN(overrides[key]) ? '' : overrides[key] ?? inferred}
                  onChange={(event) => {
                    const value = event.currentTarget.valueAsNumber
                    setCustom({ context, values: { ...overrides, [key]: value } })
                  }} />
                </label>
              })}
            </div>
            {Object.keys(overrides).length > 0 && <Button variant="ghost" onClick={() => setCustom(undefined)}>恢复物理规则默认值</Button>}
          </details>}
        </fieldset>
        {selected && <fieldset className="chaos-sweep-box" data-open={sweep || undefined} disabled={running}>
          <div className="chaos-inline chaos-sweep-head">
            <label htmlFor="chaos-enable-sweep">
              <strong>参数扫描</strong>
              <span className="chaos-sweep-hint">开启一维分岔图或二维 Lyapunov 稳定性热图</span>
            </label>
            <Switch id="chaos-enable-sweep" checked={sweep} disabled={running} onCheckedChange={setSweep} />
          </div>
          {sweep && <div className="chaos-fields">
            <label className="chaos-field">扫描形式
              <select value={dense ? 'dense' : 'single'} onChange={event => {
                const enabled = event.currentTarget.value === 'dense'
                setDense(enabled)
                setPoints(enabled ? 224 : 48)
                if (enabled) setSteps(1024)
              }}>
                <option value="single">一维分岔图</option>
                <option value="dense">二维 Lyapunov 图</option>
              </select>
            </label>
            <label className="chaos-field">扫描参数
              <select value={parameter} onChange={(event) => { setParameter(event.currentTarget.value); setRange(undefined) }}>
                {config.params.map(([key, label]) => <option key={key} value={key}>{label}</option>)}
              </select>
            </label>
            <label className="chaos-field">采样点
              <input type="number" min={2} max={dense ? 256 : 128} step={1} required value={Number.isNaN(points) ? '' : points}
                onChange={(event) => setPoints(event.currentTarget.valueAsNumber)} />
            </label>
            <label className="chaos-field">下限
              <input type="number" min={selected[3]} max={selected[4]} step="any" required value={Number.isNaN(start) ? '' : start}
                onChange={(event) => setRange([event.currentTarget.valueAsNumber, end])} />
            </label>
            <label className="chaos-field">上限
              <input type="number" min={selected[3]} max={selected[4]} step="any" required value={Number.isNaN(end) ? '' : end}
                onChange={(event) => setRange([start, event.currentTarget.valueAsNumber])} />
            </label>
            {dense && ySelected && <>
              <label className="chaos-field">第二轴参数
                <select value={ySelected[0]} onChange={event => setYParameter(event.currentTarget.value)}>
                  {yOptions.map(([key, label]) => <option key={key} value={key}>{label}</option>)}
                </select>
              </label>
              <label className="chaos-field">第二轴采样点
                <input type="number" min={2} max={256} step={1} required value={Number.isNaN(yPoints) ? '' : yPoints}
                  onChange={event => setYPoints(event.currentTarget.valueAsNumber)} />
              </label>
            </>}
          </div>}
        </fieldset>}
        <Button variant="primary" type="submit" disabled={running}>{running ? '实验运行中…' : '运行实验'}</Button>
      </form>
      {problem && <Banner>{problem}</Banner>}
      <section className="chaos-stack" aria-label="实验结果">
        {completed && <>
          <div className="chaos-runline">
            <h3>{models[completed.model].name} · 相轨迹</h3>
            <Badge tone={completed.result.regime === 'divergent_breakdown' ? 'negative' : 'accent'}>
              {regimeNames[completed.result.regime] ?? completed.result.regime}
            </Badge>
          </div>
          <dl className="chaos-run-numbers">
            {completed.model !== 'live_world' && <div data-unstable={(completed.result.lyapunov_lambda ?? 0) > 0}>
              <dt>最大 Lyapunov 指数 λ</dt>
              <dd title={String(completed.result.lyapunov_lambda ?? '')}>
                {completed.result.lyapunov_lambda === null ? '—'
                  : `${completed.result.lyapunov_lambda.toPrecision(6)} / ${completed.result.lyapunov_time_unit === 'model_time' ? '模型时间' : '步'}`}
              </dd>
            </div>}
            <div>
              <dt>完成 / 请求</dt>
              <dd>{completed.result.steps_completed.toLocaleString()} / {completed.steps.toLocaleString()} 步</dd>
            </div>
            {completed.result.sweep_backend && <div><dt>扫描计算</dt><dd>{completed.result.sweep_backend}</dd></div>}
          </dl>
        </>}
        <ChaosTrajectory result={completed?.result} running={running} />
        {completed && completed.result.bifurcation.length > 0 && <div className="chaos-stack chaos-bifurcation">
          <h3>{completed.yLabel ? '二维 Lyapunov 图' : '分岔图'}</h3>
          {completed.yLabel
            ? <StabilityMap result={completed.result} xLabel={completed.parameter} yLabel={completed.yLabel} />
            : <Bifurcation result={completed.result} parameter={completed.parameter} />}
        </div>}
      </section>
    </div>
  </Panel>
}

export default function Chaos() {
  return <div className="chaos-view">
    <div className="chaos-stack"><PhysicsEditor /><InstitutionsEditor /></div>
    <Experiment />
  </div>
}
