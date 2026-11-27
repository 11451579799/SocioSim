import { ArrowUpRight, Atom, ChevronDown, Network, Zap } from 'lucide-react'
import { useContext, useState } from 'react'
import type { ReactNode } from 'react'
import { resolvePhysicsPreset } from '../lib/physics-presets'
import type { StateSnapshotDto } from '../lib/types'
import { WorkbenchNavigation } from '../lib/workbench-navigation'
import { Button } from '../components/ui'
import { presetNames } from './ChaosConfig'

const cards = [
  { id: 'schools', title: '学派预设', Icon: Atom, summary: '工资、定价、信用与技术规则' },
  { id: 'shocks', title: '外生冲击', Icon: Zap, summary: '选择冲击类型与持续月数' },
  { id: 'events', title: '中观事件', Icon: Network, summary: '供货、发票与银行减值' },
] as const
type Card = typeof cards[number]['id']

export function CockpitPreviews({ snapshot, shocks }: { snapshot: StateSnapshotDto; shocks: ReactNode }) {
  const openWorkbench = useContext(WorkbenchNavigation)
  const [pointer, setPointer] = useState<Card>()
  const [focus, setFocus] = useState<Card>()
  const [locked, setLocked] = useState<Card>()
  const preset = resolvePhysicsPreset(snapshot.world_physics, snapshot.physics_presets)
  const activeShock = snapshot.shock_options.find(option => option.id === snapshot.active_shock)
  const readings = {
    schools: preset === 'custom' ? '当前公理：自定义' : `当前公理：${presetNames[preset]}`,
    shocks: snapshot.shock_ticks_remaining ? `${activeShock?.label_zh ?? snapshot.active_shock} · 余 ${snapshot.shock_ticks_remaining} 月` : '无激活冲击',
    events: '供货中断 → 逾期发票 → 信用损失',
  }
  const active = locked ?? pointer ?? focus
  const hints = active ? readings[active] : '移入查看读数，点击展开。'
  return <section className="cockpit-previews" aria-label="实验入口">
    <div className="cockpit-preview-cards" onPointerLeave={() => setPointer(undefined)}
      onBlur={event => { if (!event.currentTarget.contains(event.relatedTarget)) setFocus(undefined) }}>
      {cards.map(({ id, title, summary, Icon }) => <button key={id} type="button" data-preview-card={id}
        aria-expanded={locked === id} aria-controls="cockpit-preview-drawer" data-active={active === id}
        onPointerEnter={event => { if (event.pointerType === 'mouse' || event.pointerType === 'pen') setPointer(id) }}
        onFocus={() => setFocus(id)} onClick={() => setLocked(previous => previous === id ? undefined : id)}>
        <Icon size={18} aria-hidden /><span><strong>{title}</strong><small>{summary}</small></span><ChevronDown size={14} aria-hidden />
      </button>)}
    </div>
    <p className="cockpit-preview-reading">{hints}</p>
    <div className="cockpit-preview-drawer" id="cockpit-preview-drawer" data-open={Boolean(locked)}
      inert={!locked} aria-hidden={!locked}>
      <div className="cockpit-preview-clip">
        {locked === 'schools' && <div className="cockpit-preview-detail">
          <div><strong>世界公理学派</strong><p>{snapshot.physics_presets.map(id => presetNames[id]).join(' / ')}</p></div>
          <Button onClick={() => openWorkbench('chaos')}>配置世界公理 <ArrowUpRight size={14} aria-hidden /></Button>
        </div>}
        <div hidden={locked !== 'shocks'}>{shocks}</div>
        {locked === 'events' && <div className="cockpit-preview-detail">
          <div><strong>中观传染对照</strong><p>比较银行紧急信贷、企业赊销与现款交易下的减值路径。</p></div>
          <Button onClick={() => openWorkbench('contagion')}>查看中观事件 <ArrowUpRight size={14} aria-hidden /></Button>
        </div>}
      </div>
    </div>
  </section>
}
