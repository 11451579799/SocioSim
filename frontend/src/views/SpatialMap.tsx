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

const readingHeight = 20

interface MapPoint {
  x: number
  y: number
}

interface ReadingPlacement extends MapPoint {
  halfWidth: number
}

function placeReading(
  point: MapPoint, width: number, height: number, halfWidth: number,
  placed: ReadingPlacement[], anchors: readonly (MapPoint & { visible: boolean })[],
) {
  if (width <= 2 * halfWidth + 12) return undefined
  const side = halfWidth + 14
  // Prefer short stems. A wider spread lets close hubs keep separate labels on small screens.
  const offsets = [
    [0, -23], [-side, -17], [side, -17], [-side, 9], [side, 9],
    [0, -47], [-side, -41], [side, -41], [-side * 1.7, -7], [side * 1.7, -7],
    [0, -71], [-side, -65], [side, -65],
  ]
  for (const [dx, dy] of offsets) {
    const x = Math.max(halfWidth + 6, Math.min(width - halfWidth - 6, point.x + dx))
    const y = point.y + dy
    if (y < readingHeight / 2 + 5 || y > height - readingHeight / 2 - 5) continue
    if (placed.some(other => Math.abs(x - other.x) < halfWidth + other.halfWidth + 4
      && Math.abs(y - other.y) < readingHeight + 4)) continue
    if (anchors.some(other => other.visible && Math.abs(x - other.x) < halfWidth + 10
      && Math.abs(y - other.y) < readingHeight / 2 + 10)) continue
    return { x, y, halfWidth }
  }
}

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
  const readings = useRef(new Map<string, SVGGElement>())
  const scene = useRef<ReturnType<typeof createSpatialScene>>(null)
  const data = useMemo(() => mapData(regions, corridors, metric), [regions, corridors, metric])
  const current = data.hubs.find(item => item.key === selection) ?? data.links.find(item => item.key === selection) ?? data.hubs[0]
  const activeKey = current?.key
  const metricLabel = metrics.find(item => item.id === metric)?.label
  const hubReadings = data.hubs.map(hub => ({ hub, value: metric === 'rent' ? fmt(hub.value) : pct(hub.value) }))
  const frame = useRef({ data, activeKey, camera })

  const choose = useCallback((key: string) => {
    setSelection(key)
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
        const placed: ReadingPlacement[] = []
        const hubs = frame.current.data.hubs
        for (const { key, x, y, footX, footY, visible } of anchors) {
          const line = leaders.current.get(key)
          const reading = readings.current.get(key)
          const index = hubs.findIndex(hub => hub.key === key)
          if (!line || !reading || index < 0) continue
          const elbow = height - 12
          line.style.visibility = visible && footY < elbow ? 'visible' : 'hidden'
          if (visible && footY < elbow) {
            const endX = width * (index + .5) / hubs.length
            const exitY = Math.max(footY, elbow - 28)
            line.setAttribute('d', `M${footX},${footY} V${exitY} L${endX},${elbow} V${height}`)
          }

          const label = visible ? placeReading({ x, y }, width, height, Number(reading.dataset.width) / 2, placed, anchors) : undefined
          reading.style.visibility = label ? 'visible' : 'hidden'
          if (!label) continue
          placed.push(label)
          reading.setAttribute('transform', `translate(${label.x},${label.y})`)
          const stem = reading.querySelector('line')
          const dx = x - label.x
          const dy = y - label.y - 4
          const edge = Math.max(Math.abs(dx) / label.halfWidth, Math.abs(dy) / (readingHeight / 2))
          stem?.setAttribute('x1', String(dx / edge))
          stem?.setAttribute('y1', String(dy / edge))
          stem?.setAttribute('x2', String(dx))
          stem?.setAttribute('y2', String(dy))
        }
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
            {data.hubs.map(hub => <path key={hub.key} className="spatial-hub-guide"
              visibility="hidden" data-selected={hub.key === activeKey}
              ref={node => { if (node) leaders.current.set(hub.key, node); else leaders.current.delete(hub.key) }} />)}
            {hubReadings.map(({ hub, value }) => {
              const width = Math.max(38, value.length * 7 + 13)
              return <g key={hub.key} className="spatial-hub-reading" visibility="hidden"
                data-width={width} data-selected={hub.key === activeKey}
                ref={node => { if (node) readings.current.set(hub.key, node); else readings.current.delete(hub.key) }}>
                <line />
                <rect x={-width / 2} y={-readingHeight / 2} width={width} height={readingHeight} rx={3} />
                <text textAnchor="middle" dominantBaseline="central">{value}</text>
              </g>
            })}
          </svg>}
        </div>
        <div className="spatial-hub-rail" role="group" aria-label="区域枢纽">
          {hubReadings.map(({ hub, value }, index) => <button key={hub.key} type="button"
            aria-pressed={activeKey === hub.key} aria-label={hub.region.name_zh} aria-description={`${metricLabel} ${value}`}
            onClick={() => choose(hub.key)}>
            <div><span>{sampleId(index)}</span><strong>{hub.region.name_zh}</strong></div>
          </button>)}
        </div>
        <figcaption className="spatial-atlas-caption">
          <span>72–136° E / 17–54° N · 等高距 400 m</span>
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
