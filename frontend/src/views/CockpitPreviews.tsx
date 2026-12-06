import { ArrowUpRight, Atom, ChevronDown, Network, Zap } from 'lucide-react'
import { useContext, useState } from 'react'
import type { ReactNode } from 'react'
import type { StateSnapshotDto } from '../lib/types'
import { WorkbenchNavigation } from '../lib/workbench-navigation'
import { Button } from '../components/ui'

const cards = [
  { id: 'shocks', title: '外生冲击', Icon: Zap, summary: '智能仿真或手动注入冲击' },
  { id: 'schools', title: '世界物理', Icon: Atom, summary: '经济学派闭合与行为规则' },
  { id: 'events', title: '中观事件', Icon: Network, summary: '供货、发票与银行减值链' },
] as const
type Card = typeof cards[number]['id']

export function CockpitPreviews({ snapshot, shocks }: { snapshot: StateSnapshotDto; shocks: ReactNode }) {
  const openWorkbench = useContext(WorkbenchNavigation)
  const [pointer, setPointer] = useState<Card>()
  const [focus, setFocus] = useState<Card>()
  const [locked, setLocked] = useState<Card | undefined>('shocks')

  const school = snapshot.economic_schools?.find((option) => option.id === snapshot.active_economic_school)
  const activeShock = snapshot.shock_options.find((option) => option.id === snapshot.active_shock)

  const readings: Record<Card, { label: string; text: string; detail?: string }> = {
    schools: {
      label: '世界物理',
      text: school?.label_zh ?? '当前世界采用自定义经济闭合',
      detail: school?.mechanism_zh,
    },
    shocks: {
      label: '外生冲击',
      text: snapshot.shock_ticks_remaining
        ? `${activeShock?.label_zh ?? snapshot.active_shock} · ${snapshot.shock_recovering ? '恢复期剩余' : '预计结束还需'} ${snapshot.shock_ticks_remaining} 月`
        : snapshot.smart_shock_enabled ? '智能仿真已开启 · 当前平稳' : '无激活外生冲击',
    },
    events: {
      label: '中观事件',
      text: '供货中断 → 逾期发票 → 银行减值与信用收紧',
    },
  }

  const active = pointer ?? focus ?? locked
  const activeReading = active ? readings[active] : readings.shocks
  const isInteracting = Boolean(pointer || focus || locked)

  return <section className="cockpit-previews" data-interacting={isInteracting} aria-label="实验入口">
    <div
      className="cockpit-preview-cards"
      onPointerLeave={() => setPointer(undefined)}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) setFocus(undefined)
      }}
    >
      {cards.map(({ id, title, summary, Icon }) => {
        const isActive = active === id
        const isExpanded = locked === id
        const isHighlighted = pointer === id || focus === id
        return <button
          key={id}
          type="button"
          data-preview-card={id}
          aria-expanded={isExpanded}
          aria-controls="cockpit-preview-drawer"
          data-active={isActive}
          data-highlighted={isHighlighted}
          onPointerEnter={(event) => {
            if (event.pointerType === 'mouse' || event.pointerType === 'pen') setPointer(id)
          }}
          onFocus={() => setFocus(id)}
          onClick={() => setLocked((previous) => (previous === id ? undefined : id))}
        >
          <span className="cockpit-preview-shell">
            <span className="cockpit-preview-icon" aria-hidden="true">
              <Icon size={18} />
            </span>
            <span className="cockpit-preview-copy">
              <strong>{title}</strong>
              <small>{summary}</small>
            </span>
            <span className="cockpit-preview-chevron" aria-hidden="true">
              <ChevronDown size={15} />
            </span>
          </span>
        </button>
      })}
    </div>

    <div className="cockpit-preview-reading" role="status" aria-live="polite" data-active={Boolean(active)}>
      <span className="cockpit-preview-tag">{activeReading.label}</span>
      <span className="cockpit-preview-reading-text" key={active ?? 'default'}>
        {activeReading.text}
      </span>
    </div>

    <div
      className="cockpit-preview-drawer"
      id="cockpit-preview-drawer"
      data-open={Boolean(locked)}
      inert={!locked}
      aria-hidden={!locked}
    >
      <div className="cockpit-preview-clip">
        {locked === 'schools' && <div className="cockpit-preview-detail">
          <div className="cockpit-preview-detail-copy">
            <strong>当前经济学派配置</strong>
            <p>{readings.schools.text}{readings.schools.detail ? ` — ${readings.schools.detail}` : ''}</p>
          </div>
          <Button variant="primary" onClick={() => openWorkbench('chaos')}>
            配置世界物理 <ArrowUpRight size={14} aria-hidden />
          </Button>
        </div>}
        <div hidden={locked !== 'shocks'}>{shocks}</div>
        {locked === 'events' && <div className="cockpit-preview-detail">
          <div className="cockpit-preview-detail-copy">
            <strong>中观传染对照实验</strong>
            <p>比较临时授信 (LOLR)、贸易信用与纯现金结算下的供应断供、发票逾期与银行减值传导路径。</p>
          </div>
          <Button variant="primary" onClick={() => openWorkbench('contagion')}>
            查看中观事件 <ArrowUpRight size={14} aria-hidden />
          </Button>
        </div>}
      </div>
    </div>
  </section>
}
