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
      bar.time = monthTime(report.tick)
      bar.samples += 1
    } else {
      quarters.set(quarter, { time: monthTime(report.tick), open, high, low, close: index,
        firstTick: report.tick, lastTick: report.tick, samples: 1 })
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
  priorTick?: number
  beforeUpdate?: LogicalRange | null
  requested?: { range: TerminalRange; from: number; to: number }
}

const shortNumber = new Intl.NumberFormat('zh-CN', { notation: 'compact', maximumFractionDigits: 2 })
const minimumScaleWidth = 66

export function TerminalChart({ history, range }: { history: TerminalReport[]; range: TerminalRange }) {
  const element = useRef<HTMLDivElement>(null)
  const handles = useRef<ChartHandles | null>(null)
  const theme = useSession(state => state.theme)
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
      layout: { background: { type: ColorType.Solid, color: color('--terminal-surface') }, textColor,
        fontSize: 11, fontFamily: color('--mono'),
        panes: { separatorColor: guide, separatorHoverColor: color('--terminal-anchor') } },
      grid: { vertLines: { color: grid }, horzLines: { color: grid } },
      crosshair: { horzLine: { color: guide, labelBackgroundColor: color('--terminal-crosshair-label') },
        vertLine: { color: guide, labelBackgroundColor: color('--terminal-crosshair-label') } },
      handleScale: { mouseWheel: true, pinch: true },
      rightPriceScale: scaleOptions,
      leftPriceScale: scaleOptions,
      timeScale: { borderColor: guide, rightOffset: 0.6, tickMarkFormatter: monthLabel, lockVisibleTimeRangeOnResize: true },
      localization: { timeFormatter: monthLabel },
    })
    handles.current = {
      chart,
      candles: chart.addSeries(CandlestickSeries, { upColor: up, downColor: down, wickUpColor: up,
        wickDownColor: down, borderVisible: false, priceLineVisible: false }),
      anchor: chart.addSeries(LineSeries, { color: color('--terminal-anchor'), lineWidth: 2,
        lineStyle: LineStyle.Dashed, priceLineVisible: false, lastValueVisible: false }),
    }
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
    function onVisibleRange(range: LogicalRange | null) {
      if (range) container!.dataset.visibleBars = (range.to - range.from).toFixed(4)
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
    if (!api) return
    api.beforeUpdate = api.chart.timeScale().getVisibleLogicalRange()
    api.candles.setData(candles.map(({ time, open, high, low, close }) => ({ time, open, high, low, close })))
    api.anchor.setData(monthlyLine(history, report => report.finance.fundamental_value))
  }, [candles, history, theme])

  useEffect(() => {
    const api = handles.current
    const container = element.current
    if (!api || !container) return
    api.chart.applyOptions({ leftPriceScale: { visible: showMacro } })
    if (!showMacro) return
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
      pane.priceScale(axis).applyOptions({ textColor: axisColors[index], tickMarkDensity: 2.8,
        scaleMargins: { top: 0.14, bottom: 0.14 } })
    }
    if (container.clientHeight) pane.setHeight(Math.round(container.clientHeight * 0.36))
    return () => {
      if (handles.current === api) {
        api.chart.removePane(1)
        api.macro = undefined
      }
    }
  }, [oscillator, showMacro, theme])

  useEffect(() => {
    handles.current?.macro?.forEach((line, index) => {
      line.setData(monthlyLine(history, report => oscillator.values(report)[index]))
    })
  }, [history, oscillator, showMacro, theme])

  useEffect(() => {
    const api = handles.current
    if (!api || history.length === 0) return
    const scale = api.chart.timeScale()
    const threshold = range === 'ALL' ? -Infinity : history[history.length - 1].tick - parseInt(range, 10) + 1
    const first = history.findIndex(report => report.tick >= threshold)
    const last = history.length - 1
    const requested = { range, from: first - 0.65, to: last + 0.65 }
    const prior = api.requested
    const oldView = api.beforeUpdate ?? scale.getVisibleLogicalRange()
    const moved = prior && oldView && (Math.abs(oldView.from - prior.from) > 0.08 || Math.abs(oldView.to - prior.to) > 0.08)
    if (api.beforeUpdate && moved && prior.range === range && api.priorTick !== undefined) {
      const offset = api.priorTick - history[0].tick
      scale.setVisibleLogicalRange({ from: oldView.from + offset, to: oldView.to + offset })
    } else if (!prior || prior.range !== range || api.beforeUpdate || api.priorTick === undefined) {
      scale.setVisibleLogicalRange(requested)
    }
    api.beforeUpdate = undefined
    api.priorTick = history[0].tick
    api.requested = requested
  }, [history, range, theme])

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
      每 3 个模拟月按月末股指生成一根 K 线，首末样本为开收盘，中间样本也计入最高和最低。K 线对齐该季度最后一个可用样本，宏观副图按月显示。
      {current && current.samples < 3 && <> 最新季度目前有 {current.samples}/3 个月样本。</>}
    </p>
  </>
}
