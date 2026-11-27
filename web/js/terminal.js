import { bindPolicy, escapeHtml, fmt, metrics, pct, sectionHead, sectorControls, signed, syncPolicy } from './ui.js'

const chartModes = [
  ['candles', 'OHLC K线'],
  ['stock', '股指'],
  ['fundamental', '基本面估值锚'],
]
const timeframes = [['24', '24M'], ['60', '60M'], ['120', '120M'], ['all', 'ALL']]
const oscillators = {
  money: { label: 'Real GDP & M1', names: ['实际 GDP', 'M1'], units: ['', ''], values: [r => r.real_gdp, r => r.money_supply_m1] },
  profit: { label: 'TRPF Profit % vs OCC', names: ['一般利润率', 'OCC'], units: ['%', '×'], values: [r => r.marxian.general_profit_rate * 100, r => r.marxian.organic_composition_occ] },
  prices: { label: 'CPI % vs Nominal Wage', names: ['月度 CPI', '名义工资'], units: ['%', ''], values: [r => r.inflation_monthly * 100, r => r.nominal_wage] },
  society: { label: 'Stability % vs Carbon Temp °C', names: ['社会稳定', '升温异常'], units: ['%', '°C'], values: [r => r.politics.social_stability_index * 100, r => r.ecology.temperature_anomaly_c] },
}
const columns = [
  ['name_zh', '产业'], ['price', '价格 Pₛ'], ['labor_value', '劳动价值 vₛ'], ['output', '产出'],
]
const numberAxis = new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 })
const smallNumberAxis = new Intl.NumberFormat('en', { maximumFractionDigits: 3 })
const sectorNameSort = new Intl.Collator('zh-CN')
const chartBounds = { top: 24, bottom: 29, left: 62, right: 70 }
const buttons = (key, options, current) => options.map(([id, label]) =>
  '<button type="button" data-' + key + '="' + id + '" aria-pressed="' + (id === current) + '">' + label + '</button>'
).join('')

const closeOf = report => report.finance.stock_index
const intrinsicOf = report => report.finance.fundamental_value
const valid = Number.isFinite
const clamp = (value, min, max) => Math.max(min, Math.min(max, value))

function getCandles(history) {
  const byQuarter = new Map()
  for (const [index, report] of history.entries()) {
    const close = closeOf(report)
    if (!valid(close)) continue
    const quarter = Math.floor((report.tick - 1) / 3)
    const candle = byQuarter.get(quarter)
    if (candle) {
      candle.high = Math.max(candle.high, close)
      candle.low = Math.min(candle.low, close)
      candle.close = close
      candle.end = index
    } else {
      byQuarter.set(quarter, { open: close, high: close, low: close, close, start: index, end: index })
    }
  }
  return { bars: [...byQuarter.values()], byQuarter }
}

function movingAverage(history, length) {
  const values = []
  let sum = 0
  let count = 0
  for (const [index, report] of history.entries()) {
    const close = closeOf(report)
    if (valid(close)) {
      sum += close
      count += 1
    }
    if (index >= length) {
      const old = closeOf(history[index - length])
      if (valid(old)) {
        sum -= old
        count -= 1
      }
    }
    values.push(count === length ? sum / length : null)
  }
  return values
}

function domain(values) {
  let low = Infinity
  let high = -Infinity
  for (const value of values) {
    if (!valid(value)) continue
    low = Math.min(low, value)
    high = Math.max(high, value)
  }
  if (!valid(low)) return [0, 1]
  const margin = (high - low) * 0.12 || Math.max(Math.abs(high) * 0.04, 0.02)
  return [low - margin, high + margin]
}

function resizeCanvas(canvas) {
  const w = canvas.clientWidth
  const h = canvas.clientHeight
  if (!w || !h) return null
  const scale = window.devicePixelRatio || 1
  const px = Math.round(w * scale)
  const py = Math.round(h * scale)
  if (canvas.width !== px || canvas.height !== py) {
    canvas.width = px
    canvas.height = py
  }
  const ctx = canvas.getContext('2d')
  if (!ctx) return null
  ctx.setTransform(px / w, 0, 0, py / h, 0, 0)
  ctx.clearRect(0, 0, w, h)
  const { top, bottom, left, right } = chartBounds
  return { ctx, w, h, x0: left, x1: Math.max(w - right, left + 1), y0: top, y1: Math.max(h - bottom, top + 1) }
}

function trace(ctx, data, x, y, color, dashed = false) {
  ctx.beginPath()
  ctx.strokeStyle = color
  ctx.lineWidth = 1.6
  if (dashed) ctx.setLineDash([5, 4])
  let continuous = false
  for (const [index, value] of data) {
    if (!valid(value)) {
      continuous = false
      continue
    }
    if (continuous) ctx.lineTo(x(index), y(value))
    else {
      ctx.moveTo(x(index), y(value))
      ctx.lineTo(x(index) + 0.1, y(value))
    }
    continuous = true
  }
  ctx.stroke()
  ctx.setLineDash([])
}

function grid(chart, ticks, x, domains, colors) {
  const { ctx, x0, x1, y0, y1 } = chart
  ctx.font = '11px ui-monospace, Consolas, monospace'
  ctx.textBaseline = 'middle'
  ctx.lineWidth = 1
  for (let i = 0; i <= 4; i++) {
    const y = y0 + (y1 - y0) * i / 4
    ctx.strokeStyle = colors.grid
    ctx.beginPath()
    ctx.moveTo(x0, y)
    ctx.lineTo(x1, y)
    ctx.stroke()
    domains.forEach(([lo, hi, unit = '', color], j) => {
      const value = hi - (hi - lo) * i / 4
      ctx.fillStyle = color || colors.muted
      ctx.textAlign = j === 0 ? 'right' : 'left'
      const formatter = Math.abs(value) < 1 ? smallNumberAxis : numberAxis
      ctx.fillText(formatter.format(value) + unit, j === 0 ? x0 - 8 : x1 + 8, y)
    })
  }
  ctx.textAlign = 'center'
  ctx.fillStyle = colors.muted
  for (const [index, tick] of ticks) {
    const pos = x(index)
    ctx.beginPath()
    ctx.moveTo(pos, y0)
    ctx.lineTo(pos, y1)
    ctx.stroke()
    ctx.fillText('T' + tick, pos, y1 + 15)
  }
}

function marker(chart, x, y, dots, colors) {
  const { ctx, x0, x1, y0, y1 } = chart
  ctx.beginPath()
  ctx.strokeStyle = colors.muted
  ctx.lineWidth = 1
  ctx.setLineDash([3, 4])
  ctx.moveTo(x, y0)
  ctx.lineTo(x, y1)
  if (valid(y) && y >= y0 && y <= y1) {
    ctx.moveTo(x0, y)
    ctx.lineTo(x1, y)
  }
  ctx.stroke()
  ctx.setLineDash([])
  for (const [dotY, color] of dots) {
    if (!valid(dotY)) continue
    ctx.beginPath()
    ctx.fillStyle = color
    ctx.arc(x, dotY, 3.5, 0, Math.PI * 2)
    ctx.fill()
  }
}

export function mountTerminal(root, app) {
  root.innerHTML = [
    '<section class="panel terminal-quote" aria-label="行情摘要"><div class="quote-grid" data-quotes></div></section>',
    '<div class="split-layout terminal-layout">',
    '<section class="panel terminal-chart-panel">',
    sectionHead('BH98-EQI / 股指走势', 'Brock–Hommes 内生信念股指'),
    '<div class="panel-body">',
    '<div class="control-line"><div class="segmented" role="group" aria-label="图表模式">',
    buttons('mode', chartModes, 'candles'), '</div>',
    '<div class="segmented" role="group" aria-label="时间窗">',
    buttons('timeframe', timeframes, '24'), '</div></div>',
    '<div class="control-line terminal-legend"><div data-price-legend></div>',
    '<div class="segmented" role="group" aria-label="移动平均线">',
    buttons('average', [['5', 'MA5'], ['12', 'MA12']], '5'), '</div></div>',
    '<div class="chart-host terminal-chart" style="position:relative">',
    '<canvas class="terminal-main-canvas" data-price-canvas tabindex="0" aria-label="股指图。使用 A 或 D 移动时间游标"></canvas>',
    '<div class="terminal-hud" data-chart-hud hidden></div></div>',
    '<div class="control-line"><label class="field">副图指标 <select data-oscillator>',
    Object.entries(oscillators).map(([key, value]) => '<option value="' + key + '">' + value.label + '</option>').join(''),
    '</select></label><span class="muted" data-osc-legend></span></div>',
    '<div class="chart-host terminal-chart"><canvas class="terminal-osc-canvas" data-osc-canvas tabindex="0" aria-label="双轴宏观指标图，与股指图共用时间游标"></canvas></div>',
    '<div class="control-line"><small class="muted" data-chart-caption></small><button type="button" data-chart-reset>重置视窗</button></div>',
    '</div></section>',
    '<div class="terminal-side"><section class="panel">',
    sectionHead('12 产业盘口', '价格与垂直一体化劳动价值'),
    '<div class="table-scroll"><table class="data-table terminal-depth"><thead><tr>',
    columns.map(([key, label]) => '<th scope="col"><button type="button" data-depth-sort="' + key + '">' + label + '<span aria-hidden="true"></span></button></th>').join(''),
    '</tr></thead><tbody data-depth-rows></tbody></table></div></section>',
    '<section class="panel terminal-inspector">',
    sectionHead('产业微观检视', '按产业调整定价、配给和救助'),
    '<div class="panel-body"><div data-micro-metrics></div><div data-micro-controls></div></div>',
    '</section></div></div>',
  ].join('')
  const get = selector => root.querySelector(selector)
  const canvases = [get('[data-price-canvas]'), get('[data-osc-canvas]')]
  const hud = get('[data-chart-hud]')
  const quotes = get('[data-quotes]')
  const caption = get('[data-chart-caption]')
  const depthRows = get('[data-depth-rows]')
  const controls = get('[data-micro-controls]')
  const inspector = get('[data-micro-metrics]')
  bindPolicy(controls, app)

  let snapshot
  let history = []
  let candleData = getCandles(history)
  let averages = {}
  let mode = 'candles'
  let oscillator = 'money'
  let timeframe = '24'
  let averageLines = new Set([5])
  let left = 0
  let count = 0
  let hover = null
  let drag
  let frame = 0
  let sort = { key: 'name_zh', direction: 1 }
  let lastQuote = ''
  let lastHud = ''
  let lastSector

  function targetCount() {
    return timeframe === 'all' ? history.length : Math.min(Number(timeframe), history.length)
  }

  function resetView() {
    count = targetCount()
    left = history.length - count
    hover = null
    schedule()
  }

  function schedule() {
    if (frame) return
    frame = requestAnimationFrame(() => {
      frame = 0
      draw()
    })
  }

  function visibleHistory() {
    return history.slice(left, left + count)
  }

  function updateQuote(visible) {
    const latest = snapshot?.latest_report
    const previous = history.at(-2)
    const close = latest?.finance.stock_index
    const prior = previous?.finance.stock_index
    const delta = valid(close) && valid(prior) && prior !== 0 ? (close / prior - 1) * 100 : null
    const change = valid(delta) ? signed(delta) + '%' : '—'
    let high = -Infinity
    let low = Infinity
    for (const report of visible) {
      const value = closeOf(report)
      if (!valid(value)) continue
      high = Math.max(high, value)
      low = Math.min(low, value)
    }
    const quoteHtml = '<div class="terminal-quote-main"><span>BH98-EQI</span><strong>'
      + fmt(close) + '</strong><small class="' + (delta < 0 ? 'negative' : 'positive') + '">' + change + ' MoM</small></div>'
      + [
        ['区间最高', fmt(high)], ['区间最低', fmt(low)], ['Tobin’s Q', fmt(latest?.finance.mean_tobin_q, 3)],
        ['EFP', pct(latest?.finance.mean_efp)], ['图表派占比', pct(latest?.finance.chartist_share)],
        ['月度 CPI', pct(latest?.inflation_monthly, 2)],
      ].map(([label, value]) => '<div><span>' + label + '</span><strong>' + value + '</strong></div>').join('')
    if (quoteHtml !== lastQuote) {
      lastQuote = quoteHtml
      quotes.innerHTML = quoteHtml
    }
  }

  function axes(chart, visible, domains, colors) {
    const [first, last] = [left - 0.5, left + count - 0.5]
    const x = index => chart.x0 + (index - first) * (chart.x1 - chart.x0) / (last - first)
    const labels = Math.min(count, Math.max(2, Math.floor((chart.x1 - chart.x0) / 63)))
    const ticks = Array.from({ length: labels }, (_, i) => {
      const offset = labels === 1 ? 0 : Math.round((count - 1) * i / (labels - 1))
      return [left + offset, visible[offset].tick]
    })
    grid(chart, ticks, x, domains, colors)
    const ys = domains.map(([lo, hi]) => value => chart.y1 - (value - lo) * (chart.y1 - chart.y0) / (hi - lo))
    return { x, ys }
  }

  function draw() {
    const visible = visibleHistory()
    updateQuote(visible)
    const priceChart = resizeCanvas(canvases[0])
    const oscChart = resizeCanvas(canvases[1])
    if (!priceChart || !oscChart) return
    const css = getComputedStyle(root)
    const color = key => css.getPropertyValue('--' + key).trim()
    const colors = {
      grid: color('hairline'), muted: color('muted'), stock: color('text'), intrinsic: color('accent'),
      up: color('green'), down: color('red'), alt: color('blue') || '#819cdb',
    }
    if (visible.length === 0) {
      for (const { ctx, w, h } of [priceChart, oscChart]) {
        ctx.fillStyle = colors.muted
        ctx.font = '13px system-ui'
        ctx.textAlign = 'center'
        ctx.fillText('等待月度观测', w / 2, h / 2)
      }
      hud.hidden = true
      return
    }

    const stock = visible.map((r, offset) => [left + offset, closeOf(r)])
    const fundamental = visible.map((r, offset) => [left + offset, intrinsicOf(r)])
    const candles = mode === 'candles'
      ? candleData.bars.filter(candle => candle.end >= left && candle.start < left + count)
      : []
    const average = [...averageLines].map(length => ({
      color: length === 5 ? colors.alt : colors.up,
      values: visible.map((_, offset) => [left + offset, averages[length][left + offset]]),
    }))
    const priceDomain = domain([
      ...fundamental.map(([, value]) => value),
      ...(mode === 'fundamental' && average.length === 0 ? [] : stock.map(([, value]) => value)),
      ...candles.flatMap(candle => [candle.high, candle.low]),
      ...average.flatMap(line => line.values.map(([, value]) => value)),
    ])
    const { x, ys: [priceY] } = axes(priceChart, visible, [priceDomain], colors)
    const { ctx, x0, x1, y0, y1 } = priceChart
    ctx.save()
    ctx.beginPath()
    ctx.rect(x0, y0, x1 - x0, y1 - y0)
    ctx.clip()
    if (mode === 'stock') trace(ctx, stock, x, priceY, colors.stock)
    const barW = clamp((x1 - x0) / count * 1.6, 1, 24)
    for (const candle of candles) {
      const position = x(clamp((candle.start + candle.end) / 2, left, left + count - 1))
      const tone = candle.close >= candle.open ? colors.up : colors.down
      ctx.strokeStyle = tone
      ctx.fillStyle = tone
      ctx.lineWidth = 1
      ctx.beginPath()
      ctx.moveTo(position, priceY(candle.high))
      ctx.lineTo(position, priceY(candle.low))
      ctx.stroke()
      const y = Math.min(priceY(candle.open), priceY(candle.close))
      ctx.fillRect(position - barW / 2, y, barW, Math.max(1.5, Math.abs(priceY(candle.open) - priceY(candle.close))))
    }
    trace(ctx, fundamental, x, priceY, colors.intrinsic, mode !== 'fundamental')
    for (const line of average) trace(ctx, line.values, x, priceY, line.color)

    const osc = oscillators[oscillator]
    const oscColors = [colors.alt, colors.up]
    const oscSamples = osc.values.map(project => visible.map((r, offset) => [left + offset, project(r)]))
    const oscDomains = oscSamples.map((series, i) => [...domain(series.map(([, value]) => value)), osc.units[i], oscColors[i]])
    const { x: oscillX, ys: oscY } = axes(oscChart, visible, oscDomains, colors)
    oscSamples.forEach((series, i) => trace(oscChart.ctx, series, oscillX, oscY[i], oscColors[i]))

    const selected = hover !== null && hover >= left && hover < left + count ? history[hover] : null
    if (selected) {
      const dots = [[priceY(intrinsicOf(selected)), colors.intrinsic]]
      if (mode !== 'fundamental') dots.push([priceY(closeOf(selected)), colors.stock])
      marker(priceChart, x(hover), dots.at(-1)[0], dots, colors)
      const oscDots = osc.values.map((project, i) => [oscY[i](project(selected)), oscColors[i]])
      marker(oscChart, oscillX(hover), oscDots[0][0], oscDots, colors)
      updateHud(selected, x(hover), priceChart.w)
    } else {
      hud.hidden = true
    }
    ctx.restore()
    const range = 'T' + visible[0].tick + '—T' + visible.at(-1).tick
    const hint = '滚轮缩放 · 拖动平移'
    const note = mode === 'candles' ? ' · O/H/L/C 汇总每三期实际收盘' : ''
    const nextCaption = range + ' · ' + hint + note
    if (caption.textContent !== nextCaption) caption.textContent = nextCaption
  }

  function updateHud(report, x, width) {
    const candle = candleData.byQuarter.get(Math.floor((report.tick - 1) / 3))
    const osc = oscillators[oscillator]
    const year = Math.floor((report.tick - 1) / 12) + 1
    const month = ((report.tick - 1) % 12) + 1
    const values = [
      ['市场股指', fmt(closeOf(report))], ['内在估值', fmt(intrinsicOf(report))],
      ...[...averageLines].map(length => ['MA' + length, fmt(averages[length][hover])]),
      ...osc.values.map((project, i) => [osc.names[i], valid(project(report)) ? fmt(project(report)) + osc.units[i] : '—']),
    ]
    const period = candle ? 'T' + history[candle.start].tick + '—T' + history[candle.end].tick : '—'
    const ohlc = candle
      ? '<small>' + period + ' 收盘聚合</small><div>O ' + fmt(candle.open) + ' · H ' + fmt(candle.high)
        + ' · L ' + fmt(candle.low) + ' · C ' + fmt(candle.close) + '</div>'
      : ''
    const content = '<strong>T' + report.tick + ' / 第 ' + year + ' 年 ' + month + ' 月</strong>'
      + ohlc + '<dl>' + values.map(([label, value]) => '<dt>' + label + '</dt><dd>' + value + '</dd>').join('') + '</dl>'
    if (content !== lastHud) {
      lastHud = content
      hud.innerHTML = content
    }
    hud.hidden = false
    const hudWidth = hud.offsetWidth
    hud.style.left = clamp(x + hudWidth + 16 < width ? x + 12 : x - hudWidth - 12, 4, Math.max(4, width - hudWidth - 4)) + 'px'
  }

  function ratio(event) {
    const rect = event.currentTarget.getBoundingClientRect()
    const plotWidth = Math.max(1, rect.width - chartBounds.left - chartBounds.right)
    return clamp((event.clientX - rect.left - chartBounds.left) / plotWidth, 0, 0.999999)
  }

  for (const canvas of canvases) {
    canvas.addEventListener('wheel', event => {
      if (count < 1 || history.length <= 3 || event.deltaY === 0) return
      const next = clamp(Math.round(count * (event.deltaY < 0 ? 0.82 : 1.22)), 3, history.length)
      if (next === count) return
      event.preventDefault()
      const anchor = ratio(event)
      left = clamp(Math.round(left + (count - next) * anchor), 0, history.length - next)
      count = next
      hover = left + Math.floor(anchor * count)
      schedule()
    }, { passive: false })
    canvas.addEventListener('pointerdown', event => {
      if (event.button !== 0 || !count) return
      drag = { id: event.pointerId, x: event.clientX, left, canvas }
      canvas.setPointerCapture(event.pointerId)
    })
    canvas.addEventListener('pointermove', event => {
      if (!count) return
      if (drag?.id === event.pointerId && drag.canvas === canvas) {
        const plotWidth = Math.max(1, canvas.clientWidth - chartBounds.left - chartBounds.right)
        const delta = Math.round((drag.x - event.clientX) * count / plotWidth)
        left = clamp(drag.left + delta, 0, history.length - count)
      }
      hover = left + Math.floor(ratio(event) * count)
      schedule()
    })
    for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) {
      canvas.addEventListener(type, event => {
        if (drag?.id === event.pointerId) drag = undefined
        if (type === 'pointercancel' || event.pointerType === 'touch') {
          hover = null
          schedule()
        }
      })
    }
    canvas.addEventListener('pointerleave', () => {
      if (drag) return
      hover = null
      schedule()
    })
    canvas.addEventListener('keydown', event => {
      if (!count || !['Home', 'End', 'a', 'd'].includes(event.key)) return
      event.preventDefault()
      if (event.key === 'Home') hover = left
      else if (event.key === 'End') hover = left + count - 1
      else hover = clamp((hover ?? left) + (event.key === 'a' ? -1 : 1), left, left + count - 1)
      schedule()
    })
  }

  function updateLegend() {
    get('[data-osc-legend]').textContent = oscillators[oscillator].names.join('（左轴） / ') + '（右轴）'
    get('[data-price-legend]').innerHTML = [
      mode === 'candles' ? '<span class="positive">■</span> 收盘 OHLC' : '',
      mode === 'stock' ? '— 市场股指' : '',
      '<span class="accent">—</span> 内在估值',
    ].filter(Boolean).join('　')
  }

  function setPressed(button, selector) {
    for (const item of root.querySelectorAll(selector)) item.setAttribute('aria-pressed', String(item === button))
  }

  root.addEventListener('click', event => {
    const button = event.target.closest('button')
    if (button?.dataset.timeframe) {
      timeframe = button.dataset.timeframe
      setPressed(button, '[data-timeframe]')
      resetView()
    }
    if (button?.dataset.mode) {
      mode = button.dataset.mode
      setPressed(button, '[data-mode]')
      updateLegend()
      schedule()
    }
    if (button?.dataset.average) {
      const length = Number(button.dataset.average)
      if (averageLines.has(length)) averageLines.delete(length)
      else averageLines.add(length)
      button.setAttribute('aria-pressed', String(averageLines.has(length)))
      schedule()
    }
    if (button?.hasAttribute('data-chart-reset')) resetView()
    if (button?.dataset.depthSort) {
      const key = button.dataset.depthSort
      sort = { key, direction: sort.key === key ? -sort.direction : (key === 'name_zh' ? 1 : -1) }
      renderOrderbook()
    }
    const row = event.target.closest('[data-depth-sector]')
    if (row) app.selectSector(Number(row.dataset.depthSector))
  })
  get('[data-oscillator]').addEventListener('change', event => {
    oscillator = event.target.value
    updateLegend()
    schedule()
  })

  function renderOrderbook() {
    if (!snapshot) return
    const focused = document.activeElement?.closest('[data-depth-sector]')?.dataset.depthSector
    const sectors = [...snapshot.sectors]
    const maxDepth = Math.max(1e-9, ...sectors.flatMap(s => [s.price, s.labor_value]))
    sectors.sort((a, b) => {
      const first = a[sort.key]
      const second = b[sort.key]
      const comparison = typeof first === 'number' ? first - second : sectorNameSort.compare(first, second)
      return comparison * sort.direction || a.index - b.index
    })
    for (const button of root.querySelectorAll('[data-depth-sort]')) {
      const sorted = sort.key === button.dataset.depthSort
      button.parentElement.setAttribute('aria-sort', sorted ? (sort.direction === 1 ? 'ascending' : 'descending') : 'none')
      button.querySelector('span').textContent = sorted ? (sort.direction === 1 ? ' ↑' : ' ↓') : ''
    }
    depthRows.innerHTML = sectors.map(sector => {
      const selected = app.sector === sector.index
      const priceDepth = clamp(sector.price / maxDepth * 100, 0, 100)
      const laborDepth = clamp(sector.labor_value / maxDepth * 100, 0, 100)
      return '<tr data-depth-sector="' + sector.index + '" class="' + (selected ? 'selected' : '') + '">'
        + '<th scope="row"><button type="button" aria-pressed="' + selected + '">' + escapeHtml(sector.name_zh) + '</button></th>'
        + '<td class="depth-bid" style="--depth:' + priceDepth + '%">' + fmt(sector.price, 3) + '</td>'
        + '<td class="depth-ask" style="--depth:' + laborDepth + '%">' + fmt(sector.labor_value, 3) + '</td>'
        + '<td>' + fmt(sector.output, 1) + '</td></tr>'
    }).join('')
    if (focused !== undefined) depthRows.querySelector('[data-depth-sector="' + focused + '"] button')?.focus({ preventScroll: true })
  }

  function renderInspector() {
    const sector = snapshot.sectors.find(item => item.index === app.sector)
    if (!sector) return
    inspector.innerHTML = metrics([
      ['部类', sector.department === 'DeptI' ? 'I · 生产资料' : 'II · 消费资料'], ['库存', fmt(sector.inventory)], ['需求', fmt(sector.demand)],
      ['存款', fmt(sector.firm_deposits)], ['银行贷款', fmt(sector.bank_loans)], ['资本存量', fmt(sector.capital_stock)],
      ['Tobin’s Q', fmt(sector.tobin_q, 3)], ['EFP', pct(sector.efp)], ['TFP', fmt(sector.tfp, 3)],
    ])
    if (!controls.childElementCount) controls.innerHTML = sectorControls(snapshot, sector.index)
    syncPolicy(controls, snapshot, sector.index)
  }

  const resize = new ResizeObserver(schedule)
  for (const canvas of canvases) resize.observe(canvas)
  updateLegend()

  return function update(state) {
    if (!state) return
    const stateChanged = snapshot !== state
    if (stateChanged) {
      const oldLength = history.length
      const wasAtRight = left + count >= oldLength
      const wasTimeframe = count === targetCount()
      const seedChanged = snapshot?.world_seed !== state.world_seed
      history = state.report_history
      candleData = getCandles(history)
      averages = { 5: movingAverage(history, 5), 12: movingAverage(history, 12) }
      if (seedChanged || history.length < oldLength) resetView()
      else {
        if (wasTimeframe && wasAtRight) count = targetCount()
        if (wasAtRight) left = history.length - count
      }
    }
    snapshot = state
    if (stateChanged || app.sector !== lastSector) {
      renderOrderbook()
      renderInspector()
      lastSector = app.sector
    }
    schedule()
  }
}
