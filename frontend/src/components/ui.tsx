import * as SwitchPrimitive from '@radix-ui/react-switch'
import { AlertTriangle, CircleAlert } from 'lucide-react'
import type { ButtonHTMLAttributes, CSSProperties, HTMLAttributes, ReactNode } from 'react'
import { cn } from '../lib/cn'

export function Button({ className, variant = 'default', type = 'button', ...props }: ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: 'default' | 'primary' | 'ghost' | 'danger'
}) {
  return <button type={type} className={cn('button', `button--${variant}`, className)} {...props} />
}

export function Panel({ title, subtitle, action, className, children }: {
  title?: ReactNode; subtitle?: ReactNode; action?: ReactNode; className?: string; children: ReactNode
}) {
  return (
    <section className={cn('panel', className)}>
      {(title || action) && (
        <header className="panel-header">
          <div className="panel-heading">{title && <h2>{title}</h2>}{subtitle && <p>{subtitle}</p>}</div>
          {action}
        </header>
      )}
      <div className="panel-body">{children}</div>
    </section>
  )
}

export function Badge({ tone = 'neutral', className, ...props }: HTMLAttributes<HTMLSpanElement> & {
  tone?: 'neutral' | 'accent' | 'positive' | 'negative'
}) {
  return <span className={cn('badge', `badge--${tone}`, className)} {...props} />
}

export function Metric({ label, value, detail, tone }: {
  label: ReactNode; value: ReactNode; detail?: ReactNode; tone?: 'positive' | 'negative' | 'accent'
}) {
  return <div className="metric">
    <div className="metric-label">{label}</div>
    <div className={cn('metric-value', tone && `text-${tone}`)}>{value}</div>
    {detail != null && <div className="metric-detail">{detail}</div>}
  </div>
}

export function Banner({ children, tone = 'error' }: { children: ReactNode; tone?: 'error' | 'warning' | 'info' }) {
  const Icon = tone === 'warning' ? AlertTriangle : CircleAlert
  return <div className={cn('banner', `banner--${tone}`)} role={tone === 'error' ? 'alert' : 'status'}><Icon size={16} aria-hidden /> <div>{children}</div></div>
}

export function Empty({ children }: { children: ReactNode }) {
  return <div className="empty-state">{children}</div>
}

export function Skeleton({ className, style }: { className?: string; style?: CSSProperties }) {
  return <div className={cn('skeleton', className)} style={style} aria-hidden="true" />
}

export function Switch({ className, ...props }: React.ComponentProps<typeof SwitchPrimitive.Root>) {
  return <SwitchPrimitive.Root className={cn('switch', className)} {...props}><SwitchPrimitive.Thumb className="switch-thumb" /></SwitchPrimitive.Root>
}
