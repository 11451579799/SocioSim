import { ArrowUpRight, Compass, Focus, Layers3 } from 'lucide-react'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { Banner, Button } from '../components/ui'
import StageLoader from '../components/StageLoader'
import { fmt, pct } from '../lib/format'
import { useSession } from '../lib/store'
import type { StateSnapshotDto } from '../lib/types'
import { corridorColor, createSpatialScene, mapData } from './spatial-scene'
import type { MapCamera, MapMetric } from './spatial-scene'
import { loadElevation } from './spatial-terrain'

const metrics: { id: MapMetric; label: string }[] = [
  { id: 'load', label: '物流负荷' },
  { id: 'rent', label: '地租指数' },
  { id: 'population', label: '人口占比' },
]

const cameras = [
  { id: 'relief', label: '斜视', Icon: Layers3 },
  { id: 'plan', label: '俯视', Icon: Compass },
  { id: 'focus', label: '聚焦', Icon: Focus },
] as const

function sampleId(index: number) {
  return String(index + 1).padStart(2, '0')
}

export default function SpatialMap({ regions, corridors }: Pick<StateSnapshotDto, 'regions' | 'corridors'>) {
  const daylight = useSession(state => state.theme === 'daylight')
  const [metric, setMetric] = useState<MapMetric>('load')
  const [selection, setSelection] = useState('')
  const [camera, setCamera] = useState<MapCamera>('relief')
  const [failed, setFailed] = useState(false)
  const [ready, setReady] = useState(false)
  const host = useRef<HTMLDivElement>(null)
  const leaders = useRef(new Map<string, SVGPathElement>())
  const pins = useRef(new Map<string, SVGCircleElement>())
  const slots = useRef(new Map<string, HTMLButtonElement>())
  const scene = useRef<ReturnType<typeof createSpatialScene>>(null)
  const data = useMemo(() => mapData(regions, corridors, metric), [regions, corridors, metric])
  const current = data.hubs.find(item => item.key === selection) ?? data.links.find(item => item.key === selection) ?? data.hubs[0]
  const activeKey = current?.key
  const frame = useRef({ data, activeKey, camera })

  const choose = useCallback((key: string) => {
    setSelection(key)
    setCamera('focus')
    scene.current?.framing('focus', key)
  }, [])

  useEffect(() => {
    frame.current = { data, activeKey, camera }
    scene.current?.setData(data, activeKey)
  }, [data, activeKey, camera])

  useEffect(() => {
    const viewport = host.current
    if (!viewport || failed) return
    let cancelled = false
    let controller: ReturnType<typeof createSpatialScene> | undefined
    setReady(false)
    void loadElevation().then(dem => {
      if (cancelled) return
      controller = createSpatialScene(viewport, dem, daylight, choose, () => setFailed(true), (anchors, width, height) => {
        // Sort the reserved rail by the screen projection. Leaders then leave the
        // field in the same order, even when the camera orbits behind the map.
        anchors.sort((a, b) => a.x - b.x)
        const surfaced: typeof anchors = []
        const selected = anchors.find(anchor => anchor.visible && anchor.key === frame.current.activeKey)
        if (selected) surfaced.push(selected)
        for (const anchor of anchors) {
          if (anchor.visible && surfaced.every(other => Math.hypot(anchor.x - other.x, anchor.y - other.y) >= 12)) surfaced.push(anchor)
        }
        anchors.forEach(({ key, x, y }, index) => {
          const line = leaders.current.get(key)
          const pin = pins.current.get(key)
          const label = slots.current.get(key)
          if (!line || !pin || !label) return
          const order = String(index)
          if (label.style.order !== order) label.style.order = order
          const show = surfaced.some(anchor => key === anchor.key)
          line.style.visibility = pin.style.visibility = show ? 'visible' : 'hidden'
          if (!show) return
          const endX = width * (index + .5) / anchors.length
          const elbow = height - 15
          const leftGap = x - (anchors[index - 1]?.x ?? 0)
          const rightGap = (anchors[index + 1]?.x ?? width) - x
          const direction = rightGap > leftGap ? 1 : -1
          const exitX = x + direction * Math.min(12, .32 * Math.max(leftGap, rightGap))
          const exitY = Math.min(elbow, Math.max(y + 6, elbow - 34))
          const tipY = Math.min(y + 8, exitY)
          line.setAttribute('d', `M${x},${y} L${exitX},${tipY} V${exitY} L${endX},${elbow} V${height}`)
          pin.setAttribute('cx', String(x))
          pin.setAttribute('cy', String(y))
        })
      }, () => setReady(true))
      scene.current = controller
      const initial = frame.current
      controller.setData(initial.data, initial.activeKey)
      if (initial.camera !== 'relief') controller.framing(initial.camera, initial.activeKey)
    }).catch(() => {
      if (!cancelled) setFailed(true)
    })
    return () => {
      cancelled = true
      controller?.dispose()
      if (scene.current === controller) scene.current = null
    }
  }, [daylight, choose, failed])

  function changeCamera(next: MapCamera) {
    setCamera(next)
    scene.current?.framing(next, activeKey)
  }

  return <section className="spatial-atlas" aria-labelledby="spatial-atlas-title">
    <header className="spatial-atlas-head">
      <div>
        <h2 id="spatial-atlas-title">五区物流拓扑</h2>
        <p>{data.hubs.length} 枢纽 / {data.links.length} 走廊</p>
      </div>
      <div className="spatial-map-toolbar">
        <div className="spatial-inline" role="group" aria-label="枢纽柱高指标">
          {metrics.map(({ id, label }) => <Button key={id} variant="ghost" aria-pressed={metric === id} onClick={() => setMetric(id)}>{label}</Button>)}
        </div>
        <div className="spatial-inline" role="group" aria-label="地图视角">
          {cameras.map(({ id, label, Icon }) => <Button key={id} variant="ghost" disabled={failed || (id === 'focus' && !current)}
            aria-pressed={camera === id} onClick={() => changeCamera(id)}><Icon size={14} aria-hidden />{label}</Button>)}
        </div>
      </div>
    </header>
    <div className="spatial-atlas-plate">
      <figure className="spatial-figure">
        <div className="spatial-map-viewport">
          <div ref={host} className="spatial-map-canvas" aria-hidden="true" />
          {failed && <div className="spatial-map-message"><Banner tone="warning">三维浮雕未能载入。可继续用枢纽和走廊清单查看数据。</Banner>
            <Button onClick={() => setFailed(false)}>重新载入浮雕</Button></div>
          }
          <StageLoader active={!failed && !ready} title="载入高程浮雕" />
          {!failed && <svg className="spatial-map-leaders" aria-hidden="true">
            {data.hubs.map(hub => <g key={hub.key} data-selected={hub.key === activeKey}>
              <path ref={node => { if (node) leaders.current.set(hub.key, node); else leaders.current.delete(hub.key) }} />
              <circle r="3.6" ref={node => { if (node) pins.current.set(hub.key, node); else pins.current.delete(hub.key) }} />
            </g>)}
          </svg>}
        </div>
        <div className="spatial-hub-rail" role="group" aria-label="区域枢纽">
          {data.hubs.map((hub, index) => <button key={hub.key} type="button" aria-pressed={activeKey === hub.key} onClick={() => choose(hub.key)}
            ref={node => { if (node) slots.current.set(hub.key, node); else slots.current.delete(hub.key) }}>
            <span>{sampleId(index)}</span><strong>{hub.region.name_zh}</strong>
          </button>)}
        </div>
        <figcaption className="spatial-atlas-caption">
          <span>72–136° E / 17–54° N · 等高距 400 m</span>
          <span>拖动旋转 · 滚轮或双指缩放 · 点选聚焦</span>
          <span>示意轮廓 / 垂向夸张 / <a href="https://github.com/tilezen/joerd/blob/master/docs/attribution.md" target="_blank" rel="noreferrer">Mapzen 高程数据</a>（NASA SRTM / NOAA ETOPO1）</span>
        </figcaption>
      </figure>
      <aside className="spatial-side" aria-label="走廊与读数">
        <div className="spatial-side-head"><h3>货运走廊</h3><span>负荷率</span></div>
        <div className="spatial-route-index" role="group" aria-label="货运走廊">
          {data.links.map((link, index) => <button type="button" key={link.key} aria-pressed={link.key === activeKey}
            aria-label={`${link.route.from_name}至${link.route.to_name}，负荷率 ${pct(link.route.load_ratio)}`}
            onClick={() => choose(link.key)}>
            <span className="spatial-route-id">{sampleId(index)}</span>
            <span className="spatial-route-ends">{link.route.from_name}<br />→ {link.route.to_name}</span>
            <strong style={{ color: corridorColor(link.route.load_ratio, daylight) }}>{pct(link.route.load_ratio, 1)}</strong>
          </button>)}
        </div>
        <div className="spatial-map-legend" aria-label="走廊负荷率图例">
          {[['<55%', 0], ['55–85%', .6], ['≥85%', .9]].map(([label, load]) =>
            <span key={label}><i style={{ background: corridorColor(Number(load), daylight) }} />{label}</span>)}
        </div>
        {current && <div className="spatial-inspection" aria-live="polite">
          <div className="inspector-morph" key={current.key}>{'region' in current ? <>
            <h3>{current.region.name_zh} <ArrowUpRight size={14} aria-hidden /></h3>
            <p>{current.region.specialization} <span>图示位置 {fmt(current.lon, 1)}°E / {fmt(current.lat, 1)}°N</span></p>
            <dl>
              <div><dt>相邻走廊加权负荷率</dt><dd>{pct(current.load)}</dd></div>
              <div><dt>地租指数</dt><dd>{fmt(current.region.land_rent_index)}</dd></div>
              <div><dt>人口占比</dt><dd>{pct(current.region.population_share)}</dd></div>
            </dl>
          </> : <>
            <h3>走廊读数 <ArrowUpRight size={14} aria-hidden /></h3>
            <p>{current.route.from_name} → {current.route.to_name}</p>
            <dl>
              <div><dt>当前负荷 / 运力</dt><dd>{fmt(current.route.current_load)} / {fmt(current.route.capacity)}</dd></div>
              <div><dt>负荷率</dt><dd>{pct(current.route.load_ratio)}</dd></div>
              <div><dt>运费率</dt><dd>{pct(current.route.freight_cost_rate)}</dd></div>
            </dl>
          </>}</div>
        </div>}
      </aside>
    </div>
  </section>
}
