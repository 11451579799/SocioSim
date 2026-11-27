import { GridComponent, LegendComponent, TooltipComponent } from 'echarts/components'
import { init, use } from 'echarts/core'
import type { EChartsCoreOption, EChartsType } from 'echarts/core'
import { CanvasRenderer } from 'echarts/renderers'
import { useEffect, useRef } from 'react'
import type { CSSProperties } from 'react'
import { useChartColors } from '../lib/chart-colors'

use([CanvasRenderer, GridComponent, LegendComponent, TooltipComponent])

export default function EChart({ option, label, height = 320, className = '' }: {
  option: EChartsCoreOption; label: string; height?: CSSProperties['height']; className?: string
}) {
  const host = useRef<HTMLDivElement>(null)
  const chart = useRef<EChartsType>(null)
  const colors = useChartColors()

  useEffect(() => {
    const element = host.current
    if (!element) return
    const instance = init(element, undefined, { renderer: 'canvas', devicePixelRatio: Math.min(devicePixelRatio, 2) })
    chart.current = instance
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
    const motion = window.matchMedia('(prefers-reduced-motion: reduce)').matches
    const tooltip = option.tooltip
    chart.current?.setOption({
      animationDuration: 280,
      animationDurationUpdate: 230,
      stateAnimation: { duration: 240, easing: 'cubicOut' },
      textStyle: { color: colors.muted, fontFamily: 'system-ui, sans-serif' },
      color: [colors.accent, colors.blue, colors.positive, colors.violet, colors.negative],
      ...option,
      ...(tooltip && typeof tooltip === 'object' && !Array.isArray(tooltip)
        ? {
            tooltip: {
              confine: true,
              renderMode: 'richText',
              backgroundColor: colors.background,
              borderColor: colors.grid,
              borderWidth: 1,
              padding: [8, 12],
              textStyle: { color: colors.text, fontSize: 12 },
              transitionDuration: 0.16,
              ...tooltip,
            },
          } : {}),
      ...(motion ? { animation: false } : {}),
    })
  }, [colors, option])

  return <div ref={host} className={`echart ${className}`} role="img" aria-label={label} style={{ height }} />
}
