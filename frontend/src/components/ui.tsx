import * as SwitchPrimitive from '@radix-ui/react-switch'
import { AlertTriangle, CircleAlert } from 'lucide-react'
import type { ButtonHTMLAttributes, HTMLAttributes, ReactNode } from 'react'

export function Button({ className = '', variant = 'default', type = 'button', ...props }: ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: 'default' | 'primary' | 'ghost' | 'danger'
}) {
  return <button type={type} className={`button button--${variant} ${className}`} {...props} />
}

export function Panel({ title, subtitle, action, className = '', children }: {
  title?: ReactNode; subtitle?: ReactNode; action?: ReactNode; className?: string; children: ReactNode
}) {
  return <section className={`panel ${className}`}>
    {(title || action) && <header className="panel-header">
      <div className="panel-heading">{title && <h2>{title}</h2>}{subtitle && <p>{subtitle}</p>}</div>
      {action}
    </header>}
    <div className="panel-body">{children}</div>
  </section>
}

export function Badge({ tone = 'neutral', className = '', ...props }: HTMLAttributes<HTMLSpanElement> & {
  tone?: 'neutral' | 'accent' | 'positive' | 'negative'
}) {
  return <span className={`badge badge--${tone} ${className}`} {...props} />
}

export function Metric({ label, value, detail, tone }: {
  label: ReactNode; value: ReactNode; detail?: ReactNode; tone?: 'positive' | 'negative' | 'accent'
}) {
  return <div className="metric">
    <div className="metric-label">{label}</div>
    <div className={`metric-value ${tone ? `text-${tone}` : ''}`}>{value}</div>
    {detail != null && <div className="metric-detail">{detail}</div>}
  </div>
}

export function Banner({ children, tone = 'error' }: { children: ReactNode; tone?: 'error' | 'warning' | 'info' }) {
  const Icon = tone === 'warning' ? AlertTriangle : CircleAlert
  return <div className={`banner banner--${tone}`} role={tone === 'error' ? 'alert' : 'status'}><Icon size={16} aria-hidden /> <div>{children}</div></div>
}

export function Empty({ children }: { children: ReactNode }) {
  return <div className="empty-state">{children}</div>
}

export function Switch({ className = '', ...props }: React.ComponentProps<typeof SwitchPrimitive.Root>) {
  return <SwitchPrimitive.Root className={`switch ${className}`} {...props}><SwitchPrimitive.Thumb className="switch-thumb" /></SwitchPrimitive.Root>
}

