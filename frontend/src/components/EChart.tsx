import { GridComponent, LegendComponent, MarkAreaComponent, TooltipComponent } from 'echarts/components'
import { init, use } from 'echarts/core'
import type { EChartsCoreOption, EChartsType } from 'echarts/core'
import { UniversalTransition } from 'echarts/features'
import { CanvasRenderer } from 'echarts/renderers'
import { useEffect, useRef } from 'react'
import type { CSSProperties } from 'react'
import { useChartColors } from '../lib/chart-colors'
import { useSession } from '../lib/store'

use([CanvasRenderer, GridComponent, LegendComponent, MarkAreaComponent, TooltipComponent, UniversalTransition])

export interface ChartHoverEvent {
  dataType?: string
  name?: string
  data?: Record<string, unknown>
}

export default function EChart({
  option,
  label,
  height = 320,
  className = '',
  onHover,
  highlightName,
}: {
  option: EChartsCoreOption
  label: string
  height?: CSSProperties['height']
  className?: string
  onHover?: (event: ChartHoverEvent | null) => void
  highlightName?: string | null
}) {
  const host = useRef<HTMLDivElement>(null)
  const chart = useRef<EChartsType>(null)
  const onHoverRef = useRef(onHover)
  onHoverRef.current = onHover
  const colors = useChartColors()
  const playing = useSession((s) => s.playing)
  const speed = useSession((s) => s.speed)

  useEffect(() => {
    const element = host.current
    if (!element) return
    const instance = init(element, undefined, { renderer: 'canvas', devicePixelRatio: Math.min(devicePixelRatio, 2) })
    chart.current = instance
    instance.on('mouseover', (params: unknown) => {
      const entry = params && typeof params === 'object' ? (params as Record<string, unknown>) : null
      if (!entry) return
      onHoverRef.current?.({
        dataType: typeof entry.dataType === 'string' ? entry.dataType : undefined,
        name: typeof entry.name === 'string' ? entry.name : undefined,
        data: entry.data && typeof entry.data === 'object' ? (entry.data as Record<string, unknown>) : undefined,
      })
    })
    const clearHover = () => onHoverRef.current?.(null)
    instance.on('mouseout', clearHover)
    instance.on('globalout', clearHover)
    const resize = new ResizeObserver(() => {
      if (element.clientWidth && element.clientHeight) instance.resize()
    })
    resize.observe(element)
    return () => {
      resize.disconnect()
      instance.dispose()
      chart.current = null
    }
  }, [])

  useEffect(() => {
    const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches
    const tooltip = option.tooltip
    // Dynamically calibrate ECharts update interpolation tempo to live playback speed
    const updateMs = playing
      ? Math.max(110, Math.min(580, Math.round(780 / Math.max(0.25, speed))))
      : 280

    chart.current?.setOption({
      animationDuration: 360,
      animationEasing: 'cubicOut',
      animationDurationUpdate: updateMs,
      animationEasingUpdate: 'cubicOut',
      universalTransition: true,
      stateAnimation: { duration: 240, easing: 'cubicOut' },
      textStyle: { color: colors.muted, fontFamily: 'Geist, Noto Sans SC, PingFang SC, Microsoft YaHei UI, sans-serif' },
      color: [colors.accent, colors.blue, colors.secondary, colors.violet, colors.negative],
      ...option,
      ...(tooltip && typeof tooltip === 'object' && !Array.isArray(tooltip)
        ? {
            tooltip: {
              confine: true,
              renderMode: 'richText',
              backgroundColor: colors.background,
              borderColor: colors.grid,
              borderWidth: 1,
              padding: [9, 13],
              textStyle: { color: colors.text, fontSize: 12 },
              transitionDuration: 0.16,
              ...tooltip,
            },
          }
        : {}),
      ...(reduced ? { animation: false } : {}),
    })
  }, [colors, option, playing, speed])

  useEffect(() => {
    const instance = chart.current
    if (!instance) return
    instance.dispatchAction({ type: 'downplay', seriesIndex: 0 })
    if (highlightName) {
      instance.dispatchAction({ type: 'highlight', seriesIndex: 0, name: highlightName })
    }
  }, [highlightName])

  return <div ref={host} className={`echart ${className}`} role="img" aria-label={label} style={{ height }} />
}
