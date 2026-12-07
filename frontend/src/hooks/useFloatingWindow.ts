import { useCallback, useEffect, useRef, useState } from 'react'
import type { PointerEvent as ReactPointerEvent } from 'react'

export type ResizeDirection = 'n' | 's' | 'e' | 'w' | 'ne' | 'nw' | 'se' | 'sw'

export interface FloatingRect {
  x: number
  y: number
  width: number
  height: number
}

interface FloatingWindowOptions {
  storageKey: string
  defaultWidth?: number
  defaultHeight?: number
  minWidth?: number
  minHeight?: number
  margin?: number
}

interface ActiveGesture {
  kind: 'drag' | ResizeDirection
  pointerId: number
  startX: number
  startY: number
  origin: FloatingRect
}

function getViewportBounds(margin: number) {
  if (typeof window === 'undefined') {
    return { vw: 1280, vh: 800, margin }
  }
  return {
    vw: Math.max(320, window.innerWidth),
    vh: Math.max(320, window.innerHeight),
    margin,
  }
}

function clampRect(
  rect: FloatingRect,
  minWidth: number,
  minHeight: number,
  margin: number,
): FloatingRect {
  const { vw, vh } = getViewportBounds(margin)
  const maxWidth = Math.max(300, vw - margin * 2)
  const maxHeight = Math.max(260, vh - margin * 2)
  const effectiveMinW = Math.min(minWidth, maxWidth)
  const effectiveMinH = Math.min(minHeight, maxHeight)

  const width = Math.max(effectiveMinW, Math.min(maxWidth, Math.round(rect.width)))
  const height = Math.max(effectiveMinH, Math.min(maxHeight, Math.round(rect.height)))
  const maxX = Math.max(margin, vw - width - margin)
  const maxY = Math.max(margin, vh - height - margin)
  const x = Math.max(margin, Math.min(maxX, Math.round(rect.x)))
  const y = Math.max(margin, Math.min(maxY, Math.round(rect.y)))

  return { x, y, width, height }
}

function computeDefaultRect(
  defaultWidth: number,
  defaultHeight: number,
  minWidth: number,
  minHeight: number,
  margin: number,
): FloatingRect {
  const { vw, vh } = getViewportBounds(margin)
  const width = Math.min(defaultWidth, vw - margin * 2)
  const height = Math.min(defaultHeight, vh - margin * 2)
  const x = Math.round((vw - width) / 2)
  const y = Math.round((vh - height) / 2)
  return clampRect({ x, y, width, height }, minWidth, minHeight, margin)
}

function loadRect(
  storageKey: string,
  defaultWidth: number,
  defaultHeight: number,
  minWidth: number,
  minHeight: number,
  margin: number,
): FloatingRect {
  const fallback = computeDefaultRect(defaultWidth, defaultHeight, minWidth, minHeight, margin)
  try {
    const raw = localStorage.getItem(storageKey)
    if (!raw) return fallback
    const parsed = JSON.parse(raw) as Partial<FloatingRect>
    if (
      typeof parsed.x === 'number' &&
      typeof parsed.y === 'number' &&
      typeof parsed.width === 'number' &&
      typeof parsed.height === 'number' &&
      Number.isFinite(parsed.x) &&
      Number.isFinite(parsed.y) &&
      Number.isFinite(parsed.width) &&
      Number.isFinite(parsed.height)
    ) {
      return clampRect(
        { x: parsed.x, y: parsed.y, width: parsed.width, height: parsed.height },
        minWidth,
        minHeight,
        margin,
      )
    }
    return fallback
  } catch {
    return fallback
  }
}

export function useFloatingWindow({
  storageKey,
  defaultWidth = 760,
  defaultHeight = 680,
  minWidth = 440,
  minHeight = 360,
  margin = 12,
}: FloatingWindowOptions) {
  const [rect, setRect] = useState<FloatingRect>(() =>
    loadRect(storageKey, defaultWidth, defaultHeight, minWidth, minHeight, margin),
  )
  const [interacting, setInteracting] = useState(false)
  const gestureRef = useRef<ActiveGesture | null>(null)
  const rectRef = useRef(rect)
  rectRef.current = rect

  const persistRect = useCallback(
    (next: FloatingRect) => {
      try {
        localStorage.setItem(storageKey, JSON.stringify(next))
      } catch {
        // Ignore storage quota / privacy mode errors.
      }
    },
    [storageKey],
  )

  useEffect(() => {
    const onResize = () => {
      setRect((prev) => {
        const clamped = clampRect(prev, minWidth, minHeight, margin)
        persistRect(clamped)
        return clamped
      })
    }
    window.addEventListener('resize', onResize)
    return () => window.removeEventListener('resize', onResize)
  }, [margin, minHeight, minWidth, persistRect])

  const beginGesture = useCallback(
    (kind: ActiveGesture['kind'], event: ReactPointerEvent<HTMLElement>) => {
      if (event.button !== 0) return
      if (kind === 'drag') {
        const target = event.target as HTMLElement | null
        if (target?.closest('button, a, input, select, textarea, [data-no-drag]')) {
          return
        }
      }
      event.preventDefault()
      event.stopPropagation()
      event.currentTarget.setPointerCapture(event.pointerId)
      gestureRef.current = {
        kind,
        pointerId: event.pointerId,
        startX: event.clientX,
        startY: event.clientY,
        origin: rectRef.current,
      }
      setInteracting(true)
    },
    [],
  )

  const onPointerMove = useCallback(
    (event: ReactPointerEvent<HTMLElement>) => {
      const gesture = gestureRef.current
      if (!gesture || gesture.pointerId !== event.pointerId) return
      const dx = event.clientX - gesture.startX
      const dy = event.clientY - gesture.startY
      const { origin, kind } = gesture

      if (kind === 'drag') {
        setRect(
          clampRect(
            { ...origin, x: origin.x + dx, y: origin.y + dy },
            minWidth,
            minHeight,
            margin,
          ),
        )
        return
      }

      const { vw, vh } = getViewportBounds(margin)
      const maxWidth = Math.max(300, vw - margin * 2)
      const maxHeight = Math.max(260, vh - margin * 2)
      const effMinW = Math.min(minWidth, maxWidth)
      const effMinH = Math.min(minHeight, maxHeight)

      let { x, y, width, height } = origin

      if (kind.includes('e')) {
        width = Math.max(effMinW, Math.min(vw - margin - origin.x, origin.width + dx))
      }
      if (kind.includes('s')) {
        height = Math.max(effMinH, Math.min(vh - margin - origin.y, origin.height + dy))
      }
      if (kind.includes('w')) {
        const right = origin.x + origin.width
        const nextX = Math.max(margin, Math.min(right - effMinW, origin.x + dx))
        x = nextX
        width = right - nextX
      }
      if (kind.includes('n')) {
        const bottom = origin.y + origin.height
        const nextY = Math.max(margin, Math.min(bottom - effMinH, origin.y + dy))
        y = nextY
        height = bottom - nextY
      }

      setRect(clampRect({ x, y, width, height }, minWidth, minHeight, margin))
    },
    [margin, minHeight, minWidth],
  )

  const endGesture = useCallback(
    (event: ReactPointerEvent<HTMLElement>) => {
      const gesture = gestureRef.current
      if (!gesture || gesture.pointerId !== event.pointerId) return
      if (event.currentTarget.hasPointerCapture(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId)
      }
      gestureRef.current = null
      setInteracting(false)
      persistRect(rectRef.current)
    },
    [persistRect],
  )

  const reset = useCallback(() => {
    const next = computeDefaultRect(defaultWidth, defaultHeight, minWidth, minHeight, margin)
    setRect(next)
    persistRect(next)
  }, [defaultHeight, defaultWidth, margin, minHeight, minWidth, persistRect])

  const dragHandlers = {
    onPointerDown: (event: ReactPointerEvent<HTMLElement>) => beginGesture('drag', event),
    onPointerMove,
    onPointerUp: endGesture,
    onPointerCancel: endGesture,
  }

  const resizeHandlers = (direction: ResizeDirection) => ({
    onPointerDown: (event: ReactPointerEvent<HTMLElement>) => beginGesture(direction, event),
    onPointerMove,
    onPointerUp: endGesture,
    onPointerCancel: endGesture,
  })

  return {
    rect,
    interacting,
    reset,
    dragHandlers,
    resizeHandlers,
  }
}
