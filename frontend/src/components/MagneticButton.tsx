import type { ButtonHTMLAttributes, PointerEvent, Ref } from 'react'

function move(event: PointerEvent<HTMLButtonElement>) {
  if (event.pointerType !== 'mouse' || !matchMedia('(hover: hover) and (prefers-reduced-motion: no-preference)').matches) return
  const button = event.currentTarget
  const { left, top, width, height } = button.getBoundingClientRect()
  const offset = (position: number, length: number) => Math.max(-4, Math.min(4, (position / length - .5) * 8))
  button.style.setProperty('--cta-x', offset(event.clientX - left, width) + 'px')
  button.style.setProperty('--cta-y', offset(event.clientY - top, height) + 'px')
}

function center(event: PointerEvent<HTMLButtonElement>) {
  event.currentTarget.style.removeProperty('--cta-x')
  event.currentTarget.style.removeProperty('--cta-y')
}

export function MagneticButton({ className, children, ref, ...props }: ButtonHTMLAttributes<HTMLButtonElement> & { ref?: Ref<HTMLButtonElement> }) {
  return <button ref={ref} type="button" className={className} onPointerMove={move} onPointerLeave={center} onPointerCancel={center} {...props}>
    <span className="magnetic-label">{children}</span>
  </button>
}
