import type { ButtonHTMLAttributes, PointerEvent, Ref } from 'react'

function move(event: PointerEvent<HTMLButtonElement>) {
  if (event.pointerType !== 'mouse' || !matchMedia('(hover: hover) and (prefers-reduced-motion: no-preference)').matches) return
  const button = event.currentTarget
  const { left, top, width, height } = button.getBoundingClientRect()
  if (!width || !height) return
  const rx = (event.clientX - left) / width - 0.5
  const ry = (event.clientY - top) / height - 0.5
  const offset = (n: number, limit: number) => Math.max(-limit, Math.min(limit, n * limit * 2))
  button.style.setProperty('--cta-x', `${offset(rx, 4.5).toFixed(2)}px`)
  button.style.setProperty('--cta-y', `${offset(ry, 3.5).toFixed(2)}px`)
  button.style.setProperty('--btn-mx', `${((rx + 0.5) * 100).toFixed(1)}%`)
  button.style.setProperty('--btn-my', `${((ry + 0.5) * 100).toFixed(1)}%`)
}

function center(event: PointerEvent<HTMLButtonElement>) {
  const button = event.currentTarget
  button.style.removeProperty('--cta-x')
  button.style.removeProperty('--cta-y')
  button.style.removeProperty('--btn-mx')
  button.style.removeProperty('--btn-my')
}

export function MagneticButton({ className, children, ref, ...props }: ButtonHTMLAttributes<HTMLButtonElement> & { ref?: Ref<HTMLButtonElement> }) {
  return (
    <button
      ref={ref}
      type="button"
      className={className}
      onPointerMove={move}
      onPointerLeave={center}
      onPointerCancel={center}
      {...props}
    >
      <span className="magnetic-label">{children}</span>
    </button>
  )
}
