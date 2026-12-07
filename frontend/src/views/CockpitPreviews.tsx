import { AnimatePresence, motion } from 'motion/react'
import { ChevronDown, Zap } from 'lucide-react'
import { useState } from 'react'
import type { ReactNode } from 'react'
import { Badge, Switch } from '../components/ui'
import { EASE_FLUID } from '../lib/morph'
import { mutate, useSession } from '../lib/store'
import type { StateSnapshotDto } from '../lib/types'

/**
 * Compact, serene Shock Command Bar with Framer Motion smooth height morphing.
 */
export function CockpitPreviews({ snapshot, shocks }: { snapshot: StateSnapshotDto; shocks: ReactNode }) {
  const busy = useSession((state) => state.busy)
  const [expanded, setExpanded] = useState(() => Boolean(snapshot.shock_ticks_remaining))

  const activeShock = snapshot.shock_options.find((option) => option.id === snapshot.active_shock)
  const hasShock = Boolean(snapshot.shock_ticks_remaining)
  const statusText = hasShock
    ? `${activeShock?.label_zh ?? snapshot.active_shock} · ${snapshot.shock_recovering ? '恢复期剩余' : '剩余'} ${snapshot.shock_ticks_remaining} 月`
    : snapshot.smart_shock_enabled
      ? '智能仿真运行中 · 当前平稳'
      : '无激活外生冲击'

  return (
    <section className="shock-deck" data-expanded={expanded} data-shocked={hasShock || undefined} aria-label="外生冲击控制台">
      <div className="shock-deck__bar">
        <button
          type="button"
          className="shock-deck__trigger"
          aria-expanded={expanded}
          aria-controls="cockpit-shock-drawer"
          onClick={() => setExpanded((prev) => !prev)}
        >
          <span className="shock-deck__icon" aria-hidden="true">
            <Zap size={14} />
          </span>
          <span className="shock-deck__title">外生冲击</span>
          <Badge tone={snapshot.shock_recovering ? 'accent' : hasShock ? 'negative' : 'neutral'}>
            {statusText}
          </Badge>
          <span className="shock-deck__chevron" aria-hidden="true">
            <ChevronDown size={14} />
          </span>
        </button>

        <div className="shock-deck__quick-switch">
          <Switch
            id="cockpit-smart-shock-inline"
            checked={Boolean(snapshot.smart_shock_enabled)}
            disabled={Boolean(busy)}
            onCheckedChange={(enabled) => void mutate('/api/shock/auto', { enabled }).catch(() => undefined)}
          />
          <label htmlFor="cockpit-smart-shock-inline">智能仿真冲击</label>
        </div>
      </div>

      <AnimatePresence initial={false}>
        {expanded && (
          <motion.div
            id="cockpit-shock-drawer"
            className="shock-deck__drawer-motion"
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ duration: 0.3, ease: EASE_FLUID }}
          >
            {shocks}
          </motion.div>
        )}
      </AnimatePresence>
    </section>
  )
}
