import { useLayoutEffect, useRef } from 'react'
import type { DependencyList, RefObject } from 'react'

/** Precision easing & critically-damped spring presets (Emil Kowalski × Linear) */
export const EASE_OUT = [0.23, 1, 0.32, 1] as const
export const EASE_FLUID = [0.32, 0.72, 0, 1] as const

export const SPRING_SNAPPY = {
  type: 'spring' as const,
  stiffness: 560,
  damping: 40,
  mass: 0.82,
}

export const SPRING_FLUID = {
  type: 'spring' as const,
  stiffness: 400,
  damping: 34,
  mass: 0.88,
}

export const SPRING_GENTLE = {
  type: 'spring' as const,
  stiffness: 290,
  damping: 30,
  mass: 1,
}

export function prefersReducedMotion(): boolean {
  return typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

/**
 * Tracks an active child element inside a container and smoothly glides a
 * concentric surface highlight behind it (zero rubbery distortion, GPU transform).
 */
export function useFluidIndicator(
  containerRef: RefObject<HTMLElement | null>,
  indicatorRef: RefObject<HTMLElement | null>,
  activeSelector: string,
  deps: DependencyList = [],
) {
  const initialized = useRef(false)

  useLayoutEffect(() => {
    const container = containerRef.current
    const indicator = indicatorRef.current
    if (!container || !indicator) return

    const sync = () => {
      const target = container.querySelector<HTMLElement>(activeSelector)
      if (!target) {
        indicator.dataset.ready = 'false'
        return
      }
      const cRect = container.getBoundingClientRect()
      const tRect = target.getBoundingClientRect()
      if (!cRect.width || !tRect.width) return

      const x = tRect.left - cRect.left + container.scrollLeft
      const y = tRect.top - cRect.top + container.scrollTop
      const w = tRect.width
      const h = tRect.height

      if (!initialized.current) {
        indicator.dataset.instant = 'true'
      }

      indicator.style.setProperty('--morph-x', `${x.toFixed(1)}px`)
      indicator.style.setProperty('--morph-y', `${y.toFixed(1)}px`)
      indicator.style.setProperty('--morph-w', `${w.toFixed(1)}px`)
      indicator.style.setProperty('--morph-h', `${h.toFixed(1)}px`)
      indicator.dataset.ready = 'true'

      if (!initialized.current) {
        initialized.current = true
        requestAnimationFrame(() => {
          delete indicator.dataset.instant
        })
      }
    }

    sync()

    const resize = new ResizeObserver(sync)
    resize.observe(container)
    for (const child of container.children) {
      if (child !== indicator) resize.observe(child)
    }

    const mutation = new MutationObserver(sync)
    mutation.observe(container, {
      subtree: true,
      attributes: true,
      attributeFilter: ['data-state', 'aria-pressed', 'aria-selected', 'data-active'],
    })

    return () => {
      resize.disconnect()
      mutation.disconnect()
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeSelector, ...deps])
}

/**
 * Circular iris-wipe View Transition originating from the theme toggle button.
 */
export function runThemeIrisTransition(apply: () => void, origin?: { x: number; y: number } | HTMLElement | null) {
  if (
    typeof document === 'undefined' ||
    typeof document.startViewTransition !== 'function' ||
    document.hidden ||
    prefersReducedMotion()
  ) {
    apply()
    return
  }

  let x = window.innerWidth - 64
  let y = 28
  if (origin instanceof HTMLElement) {
    const rect = origin.getBoundingClientRect()
    x = rect.left + rect.width / 2
    y = rect.top + rect.height / 2
  } else if (origin) {
    x = origin.x
    y = origin.y
  }

  const maxRadius = Math.hypot(
    Math.max(x, window.innerWidth - x),
    Math.max(y, window.innerHeight - y),
  )

  document.documentElement.dataset.themeMorphing = 'true'
  const transition = document.startViewTransition(apply)

  void transition.ready
    .then(() => {
      document.documentElement.animate(
        {
          clipPath: [
            `circle(0px at ${x}px ${y}px)`,
            `circle(${maxRadius}px at ${x}px ${y}px)`,
          ],
        },
        {
          duration: 460,
          easing: 'cubic-bezier(0.32, 0.72, 0, 1)',
          pseudoElement: '::view-transition-new(root)',
        },
      )
    })
    .catch(() => undefined)

  void transition.finished.catch(() => undefined).finally(() => {
    delete document.documentElement.dataset.themeMorphing
  })
}
