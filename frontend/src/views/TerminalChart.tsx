import { useEffect, useMemo, useRef, useState } from 'react'
import { CandlestickSeries, ColorType, LineSeries, LineStyle, createChart } from 'lightweight-charts'
import type { CandlestickData, IChartApi, ISeriesApi, LineData, LogicalRange, MouseEventParams, Time, UTCTimestamp, WhitespaceData } from 'lightweight-charts'
import { useSession } from '../lib/store'
import { fmt } from '../lib/format'
import type { TerminalReport } from './Terminal'

export const ranges = ['24M', '60M', '120M', 'ALL'] as const
export type TerminalRange = typeof ranges[number]

const oscillators = {
  money: {
    label: 'Real GDP & M1', names: ['实际 GDP', '私营 M1'], units: ['', ''],
    values: (r: TerminalReport) => [r.real_gdp, r.private_money_supply_m1 ?? r.money_supply_m1],
  },
  tga: {
    label: 'Private M1 vs TGA', names: ['私营 M1', '国库 TGA'], units: ['', ''],
    values: (r: TerminalReport) => [r.private_money_supply_m1 ?? r.money_supply_m1, r.treasury_tga ?? 0],
  },
  profit: {
    label: 'TRPF % vs OCC', names: ['一般利润率', '资本有机构成'], units: ['%', '×'],
    values: (r: TerminalReport) => [r.marxian.general_profit_rate * 100, r.marxian.organic_composition_occ],
  },
  prices: {
    label: 'CPI % vs Wage', names: ['月度 CPI', '名义工资'], units: ['%', ''],
    values: (r: TerminalReport) => [r.inflation_monthly * 100, r.nominal_wage],
  },
  society: {
    label: 'Stability % vs Carbon Temp', names: ['社会稳定', '升温异常'], units: ['%', ' °C'],
    values: (r: TerminalReport) => [r.politics.social_stability_index * 100, r.ecology.temperature_anomaly_c],
  },
}
type Oscillator = keyof typeof oscillators

const monthTime = (tick: number) => Date.UTC(2000, tick - 1, 1) / 1000 as UTCTimestamp
const monthLabel = (time: Time) => {
  if (typeof time !== 'number') return ''
  const date = new Date(time * 1000)
  return 'T' + ((date.getUTCFullYear() - 2000) * 12 + date.getUTCMonth() + 1)
}

type Candle = CandlestickData<UTCTimestamp> & { firstTick: number; lastTick: number; samples: number }

/**
 * Aggregates monthly stock index samples into quarterly OHLC candles anchored stably
 * at each quarter's opening tick so candles grow smoothly in place without teleporting.
 */
function aggregate(history: TerminalReport[]) {
  const quarters = new Map<number, Candle>()
  for (const report of history) {
    const index = report.finance.stock_index
    if (!Number.isFinite(index)) continue
    const hasOhlc = [report.finance.stock_open, report.finance.stock_high, report.finance.stock_low]
      .every(value => typeof value === 'number' && Number.isFinite(value))
    const open = hasOhlc ? report.finance.stock_open! : index
    const high = hasOhlc ? report.finance.stock_high! : index
    const low = hasOhlc ? report.finance.stock_low! : index
    const quarter = Math.floor((report.tick - 1) / 3)
    const bar = quarters.get(quarter)
    if (bar) {
      bar.high = Math.max(bar.high, high)
      bar.low = Math.min(bar.low, low)
      bar.close = index
      bar.lastTick = report.tick
      bar.samples += 1
    } else {
      quarters.set(quarter, {
        time: monthTime(report.tick), open, high, low, close: index,
        firstTick: report.tick, lastTick: report.tick, samples: 1,
      })
    }
  }
  return [...quarters.values()]
}

type LinePoint = LineData<UTCTimestamp> | WhitespaceData<UTCTimestamp>
const monthlyLine = (history: TerminalReport[], read: (report: TerminalReport) => number): LinePoint[] =>
  history.map(report => {
    const value = read(report)
    const time = monthTime(report.tick)
    return Number.isFinite(value) ? { time, value } : { time }
  })

interface ChartHandles {
  chart: IChartApi
  candles: ISeriesApi<'Candlestick'>
  anchor: ISeriesApi<'Line'>
  macro?: ISeriesApi<'Line'>[]
  seeded: boolean
  seededOscillator?: Oscillator
  seededShowMacro?: boolean
  priorFirstReport?: TerminalReport
  priorLastTick?: number
  liveCandle?: { time: UTCTimestamp; open: number; high: number; low: number; close: number }
  liveAnchorVal?: number
  liveMacroVals?: number[]
  requested?: { range: TerminalRange; from: number; to: number }
  animFrame?: number
  userInteracting: boolean
}

const shortNumber = new Intl.NumberFormat('zh-CN', { notation: 'compact', maximumFractionDigits: 2 })
const minimumScaleWidth = 66
const lerp = (a: number, b: number, t: number) => a + (b - a) * t

export function TerminalChart({ history, range }: { history: TerminalReport[]; range: TerminalRange }) {
  const element = useRef<HTMLDivElement>(null)
  const handles = useRef<ChartHandles | null>(null)
  const theme = useSession(state => state.theme)
  const playing = useSession(state => state.playing)
  const speed = useSession(state => state.speed)
  const [showMacro, setShowMacro] = useState(true)
  const [mode, setMode] = useState<Oscillator>('money')
  const [hoverTime, setHoverTime] = useState<number>()
  const candles = useMemo(() => aggregate(history), [history])
  const reportsByTime = useMemo(() => new Map<number, TerminalReport>(history.map(report => [monthTime(report.tick), report])), [history])
  const oscillator = oscillators[mode]
  const current = candles.at(-1)
  const macroPoint = hoverTime === undefined ? history.at(-1) : reportsByTime.get(hoverTime)
  const hoveredQuarter = macroPoint && Math.floor((macroPoint.tick - 1) / 3)
  const card = hoverTime === undefined ? current
    : candles.find(candle => Math.floor((candle.firstTick - 1) / 3) === hoveredQuarter)
  const macroValues = macroPoint ? oscillator.values(macroPoint) : []

  useEffect(() => {
    const container = element.current
    if (!container) return
    const styles = getComputedStyle(container)
    const color = (token: string) => styles.getPropertyValue(token).trim()
    const grid = color('--terminal-border')
    const textColor = color('--terminal-text')
    const guide = color('--terminal-guide')
    const up = color('--terminal-up')
    const down = color('--terminal-down')
    const scaleOptions = {
      borderColor: guide, minimumWidth: minimumScaleWidth, entireTextOnly: true, ticksVisible: true,
      scaleMargins: { top: 0.08, bottom: 0.14 },
    }
    const chart = createChart(container, {
      layout: {
        background: { type: ColorType.Solid, color: color('--terminal-surface') }, textColor,
        fontSize: 11, fontFamily: color('--mono'),
        panes: { separatorColor: guide, separatorHoverColor: color('--terminal-anchor') },
      },
      grid: { vertLines: { color: grid }, horzLines: { color: grid } },
      crosshair: {
        horzLine: { color: guide, labelBackgroundColor: color('--terminal-crosshair-label') },
        vertLine: { color: guide, labelBackgroundColor: color('--terminal-crosshair-label') },
      },
      handleScale: { mouseWheel: true, pinch: true },
      rightPriceScale: scaleOptions,
      leftPriceScale: scaleOptions,
      timeScale: { borderColor: guide, rightOffset: 0.8, tickMarkFormatter: monthLabel, lockVisibleTimeRangeOnResize: true },
      localization: { timeFormatter: monthLabel },
    })
    const api: ChartHandles = {
      chart,
      candles: chart.addSeries(CandlestickSeries, {
        upColor: up, downColor: down, wickUpColor: up,
        wickDownColor: down, borderVisible: false, priceLineVisible: false,
      }),
      anchor: chart.addSeries(LineSeries, {
        color: color('--terminal-anchor'), lineWidth: 2,
        lineStyle: LineStyle.Dashed, priceLineVisible: false, lastValueVisible: false,
      }),
      seeded: false,
      userInteracting: false,
    }
    handles.current = api

    const onPointerDown = () => {
      api.userInteracting = true
      if (api.animFrame) {
        cancelAnimationFrame(api.animFrame)
        api.animFrame = undefined
      }
    }
    const onPointerUp = () => { api.userInteracting = false }
    container.addEventListener('pointerdown', onPointerDown)
    window.addEventListener('pointerup', onPointerUp)

    let pricePillVisible = true
    function onCrosshairMove(event: MouseEventParams<Time>) {
      const time = typeof event.time === 'number' ? event.time : undefined
      setHoverTime(time)
      if (time === undefined) delete container!.dataset.crosshairTick
      else container!.dataset.crosshairTick = monthLabel(time)
      const showPricePill = event.paneIndex !== 1
      if (showPricePill !== pricePillVisible) {
        pricePillVisible = showPricePill
        chart.applyOptions({ crosshair: { horzLine: { labelVisible: showPricePill } } })
      }
    }
    function onVisibleRange(visibleRange: LogicalRange | null) {
      if (visibleRange) container!.dataset.visibleBars = (visibleRange.to - visibleRange.from).toFixed(4)
      else delete container!.dataset.visibleBars
    }
    chart.subscribeCrosshairMove(onCrosshairMove)
    chart.timeScale().subscribeVisibleLogicalRangeChange(onVisibleRange)
    const resize = () => {
      if (!container.clientWidth || !container.clientHeight) return
      chart.resize(container.clientWidth, container.clientHeight)
      chart.panes()[1]?.setHeight(Math.round(container.clientHeight * 0.36))
    }
    const observer = new ResizeObserver(resize)
    observer.observe(container)
    resize()
    return () => {
      if (api.animFrame) cancelAnimationFrame(api.animFrame)
      container.removeEventListener('pointerdown', onPointerDown)
      window.removeEventListener('pointerup', onPointerUp)
      observer.disconnect()
      chart.unsubscribeCrosshairMove(onCrosshairMove)
      chart.timeScale().unsubscribeVisibleLogicalRangeChange(onVisibleRange)
      delete container.dataset.visibleBars
      delete container.dataset.crosshairTick
      handles.current = null
      chart.remove()
    }
  }, [theme])

  useEffect(() => {
    const api = handles.current
    const container = element.current
    if (!api || !container) return
    api.chart.applyOptions({ leftPriceScale: { visible: showMacro } })
    if (!showMacro) {
      api.seededShowMacro = false
      return
    }
    const pane = api.chart.addPane()
    const styles = getComputedStyle(container)
    const axisColors = ['--terminal-macro-left', '--terminal-macro-right'].map(token => styles.getPropertyValue(token).trim())
    api.macro = oscillator.units.map((unit, index) => pane.addSeries(LineSeries, {
      color: axisColors[index],
      priceScaleId: index === 0 ? 'left' : 'right',
      lineWidth: 2, priceLineVisible: false, lastValueVisible: false,
      priceFormat: { type: 'custom', minMove: 0.01, formatter: (value: number) => shortNumber.format(value) + unit },
    }))
    for (const [index, axis] of ['left', 'right'].entries()) {
      pane.priceScale(axis).applyOptions({
        textColor: axisColors[index], tickMarkDensity: 2.8,
        scaleMargins: { top: 0.14, bottom: 0.14 },
      })
    }
    if (container.clientHeight) pane.setHeight(Math.round(container.clientHeight * 0.36))
    api.seededOscillator = undefined
    return () => {
      if (handles.current === api) {
        api.chart.removePane(1)
        api.macro = undefined
        api.liveMacroVals = undefined
        api.seededOscillator = undefined
      }
    }
  }, [oscillator, showMacro, theme])

  // Continuous zero-jump 60fps incremental update & streaming viewport glide
  useEffect(() => {
    const api = handles.current
    if (!api || history.length === 0) return
    if (api.animFrame) {
      cancelAnimationFrame(api.animFrame)
      api.animFrame = undefined
    }

    const scale = api.chart.timeScale()
    // Capture exact visible range BEFORE mutating any series (prevents 1-frame snap)
    const preView = scale.getVisibleLogicalRange()

    const firstTick = history[0].tick
    const lastReport = history[history.length - 1]
    const lastTick = lastReport.tick
    const deltaTicks = api.priorLastTick !== undefined ? lastTick - api.priorLastTick : 0

    const threshold = range === 'ALL' ? -Infinity : lastTick - parseInt(range, 10) + 1
    const firstIdx = history.findIndex(report => report.tick >= threshold)
    const lastIdx = history.length - 1
    const requested = { range, from: firstIdx - 0.65, to: lastIdx + 0.8 }
    const priorReq = api.requested
    const userPanned = Boolean(
      !playing &&
      priorReq && preView &&
      (Math.abs(preView.from - priorReq.from) > 0.25 || Math.abs(preView.to - priorReq.to) > 0.25),
    )

    const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches
    const macroNeedsSeed = showMacro && (api.seededOscillator !== mode || !api.seededShowMacro)
    const canIncrementallyUpdate =
      api.seeded &&
      !macroNeedsSeed &&
      deltaTicks >= 1 &&
      deltaTicks <= 4 &&
      // A restore can land a few months ahead on a different timeline.
      // Only appends preserve the identity of the history prefix.
      api.priorFirstReport === history[0] &&
      candles.length > 0

    const targetCandle = candles.at(-1)
    const targetAnchorVal = lastReport.finance.fundamental_value
    const targetMacroVals = oscillator.values(lastReport)

    if (!canIncrementallyUpdate || reduced || !targetCandle) {
      // Full seed (first mount, world reset, range/mode switch, or reduced motion)
      api.candles.setData(candles.map(({ time, open, high, low, close }) => ({ time, open, high, low, close })))
      api.anchor.setData(monthlyLine(history, report => report.finance.fundamental_value))
      if (showMacro && api.macro) {
        api.macro.forEach((line, idx) => {
          line.setData(monthlyLine(history, report => oscillator.values(report)[idx]))
        })
      }
      api.seeded = true
      api.seededOscillator = mode
      api.seededShowMacro = showMacro
      api.liveCandle = targetCandle ? { ...targetCandle } : undefined
      api.liveAnchorVal = targetAnchorVal
      api.liveMacroVals = [...targetMacroVals]

      // Smoothly glide viewport on range switch instead of hard snapping
      if (!reduced && preView && priorReq && priorReq.range !== range && !api.userInteracting) {
        scale.setVisibleLogicalRange(preView)
        const startAt = performance.now()
        const glideRange = (now: number) => {
          if (handles.current !== api || api.userInteracting) return
          const t = Math.min(1, (now - startAt) / 340)
          const eased = 1 - (1 - t) ** 3
          scale.setVisibleLogicalRange({
            from: lerp(preView.from, requested.from, eased),
            to: lerp(preView.to, requested.to, eased),
          })
          if (t < 1) api.animFrame = requestAnimationFrame(glideRange)
          else api.animFrame = undefined
        }
        api.animFrame = requestAnimationFrame(glideRange)
      } else if (userPanned && priorReq?.range === range && api.priorFirstReport && preView) {
        const offset = api.priorFirstReport.tick - firstTick
        scale.setVisibleLogicalRange({ from: preView.from + offset, to: preView.to + offset })
      } else {
        scale.setVisibleLogicalRange(requested)
      }
    } else {
      // Pure incremental update — ZERO setData() wipe!
      // Push any intermediate ticks (if batchTicks > 1) cleanly first
      const newReports = history.slice(-deltaTicks)
      for (let i = 0; i < newReports.length - 1; i++) {
        const r = newReports[i]
        const tSec = monthTime(r.tick)
        if (Number.isFinite(r.finance.fundamental_value)) {
          api.anchor.update({ time: tSec, value: r.finance.fundamental_value })
        }
        api.macro?.forEach((line, idx) => {
          const v = oscillator.values(r)[idx]
          if (Number.isFinite(v)) line.update({ time: tSec, value: v })
        })
      }

      const prevC = api.liveCandle
      const sameQuarter = prevC && prevC.time === targetCandle.time
      const startOpen = targetCandle.open
      const startClose = sameQuarter ? prevC.close : targetCandle.open
      const startHigh = sameQuarter ? prevC.high : targetCandle.open
      const startLow = sameQuarter ? prevC.low : targetCandle.open
      const startAnchorVal = Number.isFinite(api.liveAnchorVal) ? api.liveAnchorVal! : targetAnchorVal
      const startMacroVals = api.liveMacroVals ?? targetMacroVals
      const lastTime = monthTime(lastTick)

      // Seed the newest point at its starting value AND synchronously pin viewport so frame 0 has ZERO jump
      api.candles.update({ time: targetCandle.time, open: startOpen, high: startHigh, low: startLow, close: startClose })
      if (Number.isFinite(startAnchorVal)) {
        api.anchor.update({ time: lastTime, value: startAnchorVal })
      }
      api.macro?.forEach((line, idx) => {
        const v0 = startMacroVals[idx]
        if (Number.isFinite(v0)) line.update({ time: lastTime, value: v0 })
      })

      const panFrom = !userPanned && !api.userInteracting && preView ? preView : null
      if (panFrom) {
        scale.setVisibleLogicalRange(panFrom)
      }

      // Sync animation duration 1:1 with real playback cadence so ticks stream continuously without stop-and-go jerk
      const batchTicks = speed > 4 ? Math.max(1, Math.round(speed / 4)) : 1
      const cadenceMs = Math.max(60, Math.round((1000 * batchTicks) / Math.max(0.25, speed)))
      const duration = playing ? Math.max(90, Math.min(960, Math.round(cadenceMs * 0.96))) : 320
      const startedAt = performance.now()

      const stepFrame = (now: number) => {
        if (handles.current !== api) return
        const t = Math.min(1, (now - startedAt) / duration)
        // Continuous silky stream curve while playing; crisp cubic-out for manual step
        const panEase = playing ? t * 0.84 + (0.5 - 0.5 * Math.cos(Math.PI * t)) * 0.16 : 1 - (1 - t) ** 3
        const valEase = playing ? 0.5 - 0.5 * Math.cos(Math.PI * t) : 1 - (1 - t) ** 3

        const curCandle = {
          time: targetCandle.time,
          open: targetCandle.open,
          high: lerp(startHigh, targetCandle.high, valEase),
          low: lerp(startLow, targetCandle.low, valEase),
          close: lerp(startClose, targetCandle.close, valEase),
        }
        api.candles.update(curCandle)
        api.liveCandle = curCandle

        if (Number.isFinite(targetAnchorVal)) {
          const curA = lerp(startAnchorVal, targetAnchorVal, valEase)
          api.anchor.update({ time: lastTime, value: curA })
          api.liveAnchorVal = curA
        }

        if (api.macro) {
          const nextMacros: number[] = []
          api.macro.forEach((line, idx) => {
            const tv = targetMacroVals[idx]
            if (Number.isFinite(tv)) {
              const sv = Number.isFinite(startMacroVals[idx]) ? startMacroVals[idx] : tv
              const cv = lerp(sv, tv, valEase)
              line.update({ time: lastTime, value: cv })
              nextMacros[idx] = cv
            } else {
              nextMacros[idx] = tv
            }
          })
          api.liveMacroVals = nextMacros
        }

        if (panFrom && !api.userInteracting) {
          scale.setVisibleLogicalRange({
            from: lerp(panFrom.from, requested.from, panEase),
            to: lerp(panFrom.to, requested.to, panEase),
          })
        }

        if (t < 1) {
          api.animFrame = requestAnimationFrame(stepFrame)
        } else {
          api.animFrame = undefined
        }
      }

      api.animFrame = requestAnimationFrame(stepFrame)
    }

    api.priorFirstReport = history[0]
    api.priorLastTick = lastTick
    api.requested = requested
  }, [candles, history, oscillator, mode, showMacro, range, theme, playing, speed])

  return <>
    <div className="terminal-chart-legend">
      <span><i className="terminal-candle-key" />季度 OHLC</span>
      <span><i className="terminal-anchor-key" />月度基本面估值</span>
    </div>
    <div className="terminal-ohlc" aria-label="所选季度行情">
      {card && <>
        <span>T{card.firstTick}–T{card.lastTick} · {card.samples}/3 个月</span>
        <span>开 {fmt(card.open)}</span><span>高 {fmt(card.high)}</span>
        <span>低 {fmt(card.low)}</span><span>收 {fmt(card.close)}</span>
      </>}
    </div>
    <div className="terminal-chart-wrap" data-macro={showMacro}>
      <div className="terminal-chart" ref={element} aria-label="BH98-EQI 季度 K 线和月度宏观指标图" />
      {!history.length && <div className="terminal-chart-empty">等待首个月度报告</div>}
    </div>
    <div className="terminal-macro">
      <div className="terminal-macro-controls">
        <button type="button" className="terminal-button" aria-expanded={showMacro} onClick={() => setShowMacro(value => !value)}>
          {showMacro ? '隐藏宏观副图' : '显示宏观副图'}
        </button>
        {showMacro && <select aria-label="宏观副图指标" value={mode} onChange={event => setMode(event.target.value as Oscillator)}>
          {Object.entries(oscillators).map(([key, option]) => <option key={key} value={key}>{option.label}</option>)}
        </select>}
      </div>
      {showMacro && <dl className="terminal-macro-legend" aria-label="宏观副图双轴读数">
        {oscillator.names.map((name, index) => <div key={name} className={index ? 'terminal-macro-right' : 'terminal-macro-left'}>
          <dt>{index ? '右轴' : '左轴'} · {name}</dt>
          <dd>{fmt(macroValues[index])}{macroValues[index] === undefined ? '' : oscillator.units[index]}</dd>
        </div>)}
      </dl>}
    </div>
    <p className="terminal-chart-note">
      每 3 个模拟月按月末股指生成一根 K 线，首末样本为开收盘，中间样本也计入最高和最低。K 线锚定季度首月并随月度样本实时生长，宏观副图按月连续平滑推进。
      {current && current.samples < 3 && <> 最新季度目前有 {current.samples}/3 个月样本。</>}
    </p>
  </>
}
