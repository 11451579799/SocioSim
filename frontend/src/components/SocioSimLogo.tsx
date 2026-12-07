import { useId, useRef } from 'react'
import type { CSSProperties, PointerEvent } from 'react'
import { cn } from '../lib/cn'

export interface SocioSimLogoProps {
  size?: number
  playing?: boolean
  conserved?: boolean
  shocked?: boolean
  interactive?: boolean
  framed?: boolean
  className?: string
  style?: CSSProperties
}

const UPPER_RIBBON =
  'M47.8 20.6 C44.2 13.8 36.2 10.6 28.4 11.8 C19.8 13.1 13.8 19.6 14.4 27.1 C14.9 33.4 20.2 36.6 27.6 38.2 C31.4 39.0 34.4 39.8 36.4 41.2 C33.8 36.8 29.2 34.4 24.4 33.0 C20.4 31.8 19.6 28.6 20.5 25.4 C21.8 20.8 26.8 18.0 32.4 18.4 C37.2 18.8 41.4 21.1 44.0 24.4 Z'

const LOWER_RIBBON =
  'M16.2 43.4 C19.8 50.2 27.8 53.4 35.6 52.2 C44.2 50.9 50.2 44.4 49.6 36.9 C49.1 30.6 43.8 27.4 36.4 25.8 C32.6 25.0 29.6 24.2 27.6 22.8 C30.2 27.2 34.8 29.6 39.6 31.0 C43.6 32.2 44.4 35.4 43.5 38.6 C42.2 43.2 37.2 46.0 31.6 45.6 C26.8 45.2 22.6 42.9 20.0 39.6 Z'

const CAUSTIC_S_PATH =
  'M44.5 22.2 C40.5 16.0 33.0 13.6 26.0 15.6 C19.2 17.5 16.2 23.6 17.6 28.8 C19.0 34.0 26.2 34.8 32.0 36.6 C37.8 38.4 44.6 39.4 46.2 35.0 C47.6 30.8 44.0 27.6 37.6 26.0 C31.2 24.4 22.6 26.4 19.2 31.2'

/**
 * Sculptural Möbius-S Monogram — Monochrome-first architectural geometry
 * with cursor-tracked specular lighting, optical aperture morphing, and
 * phase-locked kinetic caustic flow while the simulation is playing.
 */
export function SocioSimLogo({
  size = 32,
  playing = false,
  conserved = true,
  shocked = false,
  interactive = true,
  framed = false,
  className,
  style,
}: SocioSimLogoProps) {
  const uid = useId().replace(/:/g, '')
  const wrapRef = useRef<HTMLSpanElement>(null)
  const topGradRef = useRef<SVGLinearGradientElement>(null)
  const botGradRef = useRef<SVGLinearGradientElement>(null)

  function handlePointerMove(event: PointerEvent<HTMLSpanElement>) {
    if (!interactive || event.pointerType !== 'mouse') return
    const el = wrapRef.current
    if (!el) return
    const rect = el.getBoundingClientRect()
    if (!rect.width || !rect.height) return
    const nx = ((event.clientX - rect.left) / rect.width - 0.5) * 2
    const ny = ((event.clientY - rect.top) / rect.height - 0.5) * 2
    el.style.setProperty('--logo-rx', `${(-ny * 12).toFixed(2)}deg`)
    el.style.setProperty('--logo-ry', `${(nx * 12).toFixed(2)}deg`)
    // Dynamically steer metallic specular light vector across both ribbons
    topGradRef.current?.setAttribute('x1', (14 + nx * 18).toFixed(1))
    topGradRef.current?.setAttribute('y1', (10 + ny * 14).toFixed(1))
    botGradRef.current?.setAttribute('x1', (50 - nx * 18).toFixed(1))
    botGradRef.current?.setAttribute('y1', (54 - ny * 14).toFixed(1))
  }

  function handlePointerLeave() {
    const el = wrapRef.current
    if (!el) return
    el.style.removeProperty('--logo-rx')
    el.style.removeProperty('--logo-ry')
    topGradRef.current?.setAttribute('x1', '14')
    topGradRef.current?.setAttribute('y1', '10')
    botGradRef.current?.setAttribute('x1', '50')
    botGradRef.current?.setAttribute('y1', '54')
  }

  const topId = `${uid}-top`
  const botId = `${uid}-bot`
  const causticId = `${uid}-caustic`

  return (
    <span
      ref={wrapRef}
      className={cn(
        'sociosim-logo instrument-mark',
        framed && 'sociosim-logo--framed',
        playing && 'is-playing',
        shocked && 'is-shocked',
        !conserved && 'is-unbalanced',
        interactive && 'is-interactive',
        className,
      )}
      style={{ '--logo-size': `${size}px`, ...style } as CSSProperties}
      aria-hidden="true"
      onPointerMove={handlePointerMove}
      onPointerLeave={handlePointerLeave}
      onPointerCancel={handlePointerLeave}
    >
      <svg className="sociosim-logo__svg" viewBox="0 0 64 64" fill="none">
        <defs>
          <linearGradient ref={topGradRef} id={topId} x1="14" y1="10" x2="48" y2="38" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="var(--logo-hi)" />
            <stop offset="56%" stopColor="var(--ink)" />
            <stop offset="100%" stopColor="var(--muted)" />
          </linearGradient>
          <linearGradient ref={botGradRef} id={botId} x1="50" y1="54" x2="16" y2="26" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor={conserved ? 'var(--brass)' : 'var(--negative)'} />
            <stop offset="52%" stopColor={conserved ? 'var(--accent)' : 'var(--negative)'} />
            <stop offset="100%" stopColor={conserved ? 'color-mix(in srgb, var(--accent) 58%, #3c1c0b)' : '#6e1912'} />
          </linearGradient>
          <linearGradient id={causticId} x1="16" y1="16" x2="48" y2="48" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="var(--logo-hi)" stopOpacity="0.95" />
            <stop offset="50%" stopColor="var(--accent)" stopOpacity="0.85" />
            <stop offset="100%" stopColor="var(--positive)" stopOpacity="0.9" />
          </linearGradient>
        </defs>

        {/* Precision Outer Optical Aperture */}
        <circle className="sociosim-logo__aperture" cx="32" cy="32" r="27.5" stroke="var(--line-strong)" strokeWidth="1" />
        <circle className="sociosim-logo__live-ring" cx="32" cy="32" r="27.5" stroke="var(--accent)" strokeWidth="1.25" pathLength="100" />

        {/* Interlocking Counter-Flowing Möbius-S Ribbons */}
        <g className="sociosim-logo__crest sociosim-logo__crest--upper">
          <path d={UPPER_RIBBON} fill={`url(#${topId})`} />
        </g>
        <g className="sociosim-logo__crest sociosim-logo__crest--lower">
          <path d={LOWER_RIBBON} fill={`url(#${botId})`} />
        </g>

        {/* Kinetic Specular Caustic Pulse (Unfurls seamlessly while Playing) */}
        <path
          className="sociosim-logo__caustic"
          d={CAUSTIC_S_PATH}
          stroke={`url(#${causticId})`}
          strokeWidth="1.65"
          strokeLinecap="round"
          pathLength="100"
        />

        {/* Coupled Conservation Poles (SFC ≡ 0) */}
        <circle className="sociosim-logo__pole sociosim-logo__pole--top" cx="31.4" cy="23.2" r="2.15" fill={conserved ? 'var(--accent)' : 'var(--negative)'} />
        <circle className="sociosim-logo__pole sociosim-logo__pole--bot" cx="32.6" cy="40.8" r="2.15" fill="var(--ink)" />
      </svg>
    </span>
  )
}
