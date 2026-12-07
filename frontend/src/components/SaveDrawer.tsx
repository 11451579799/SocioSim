import { AnimatePresence, motion } from 'motion/react'
import { BookmarkPlus, History, RotateCcw, Trash2, X } from 'lucide-react'
import { useEffect, useState } from 'react'
import { Badge, Button, Empty } from './ui'
import { post } from '../lib/api'
import { fmt } from '../lib/format'
import { EASE_FLUID, SPRING_FLUID } from '../lib/morph'
import { errorMessage, mutate, notify } from '../lib/store'
import type { SaveSlotSummary } from '../lib/types'

export function SaveDrawer({ open, onClose }: { open: boolean; onClose: () => void }) {
  const [saves, setSaves] = useState<SaveSlotSummary[]>([])
  const [label, setLabel] = useState('')
  const [busy, setBusy] = useState(false)

  const refresh = async () => {
    try {
      const res = await fetch('/api/saves', { cache: 'no-store' })
      if (res.ok) setSaves((await res.json()) as SaveSlotSummary[])
    } catch {
      // ignore transient error
    }
  }

  useEffect(() => {
    if (!open) return
    void refresh()
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !event.defaultPrevented) {
        event.preventDefault()
        onClose()
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [open, onClose])

  const createSave = async () => {
    setBusy(true)
    try {
      const data = await post('/api/saves', { label: label.trim() || undefined })
      setSaves(data.saves)
      setLabel('')
      notify(`已创建存档「${data.saved.label}」`, 'success')
    } catch (e: unknown) {
      notify(errorMessage(e), 'error')
    } finally {
      setBusy(false)
    }
  }

  const restore = async (slot: SaveSlotSummary) => {
    setBusy(true)
    try {
      await mutate('/api/saves/restore', { id: slot.id }, { quiet: true })
      notify(`已回溯至「${slot.label}」(T${slot.tick})`, 'success')
      onClose()
    } catch (e: unknown) {
      notify(errorMessage(e), 'error')
    } finally {
      setBusy(false)
    }
  }

  const remove = async (id: string) => {
    setBusy(true)
    try {
      setSaves(await post('/api/saves/delete', { id }))
    } catch (e: unknown) {
      notify(errorMessage(e), 'error')
    } finally {
      setBusy(false)
    }
  }

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          className="save-drawer-backdrop"
          role="dialog"
          aria-modal="true"
          aria-label="存档与时间回溯"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.2, ease: EASE_FLUID }}
          onClick={onClose}
        >
          <motion.div
            className="save-drawer"
            initial={{ opacity: 0, y: 12, scale: 0.965 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 8, scale: 0.975 }}
            transition={SPRING_FLUID}
            onClick={(e) => e.stopPropagation()}
          >
            <header className="save-drawer-head">
              <div>
                <h3><History size={16} aria-hidden /> 世界存档与时间回溯</h3>
                <p>完整快照引擎状态、POMDP 迷雾与政策原语，支持一键倒流读档。</p>
              </div>
              <Button variant="ghost" className="icon-button" aria-label="关闭存档面板" onClick={onClose}><X size={16} /></Button>
            </header>

            <div className="save-drawer-create">
              <input
                type="text"
                placeholder="输入存档名称（留空则自动命名）"
                value={label}
                onChange={(e) => setLabel(e.target.value)}
                onKeyDown={(e) => { if (e.key === 'Enter') void createSave() }}
              />
              <Button variant="primary" disabled={busy} onClick={() => void createSave()}>
                <BookmarkPlus size={15} /> 创建存档
              </Button>
            </div>

            <div className="save-drawer-list">
              {saves.length === 0 ? (
                <Empty>暂无存档记录</Empty>
              ) : saves.map((slot) => (
                <div key={slot.id} className="save-slot-row">
                  <div className="save-slot-meta">
                    <strong>{slot.label}</strong>
                    <span>T{slot.tick} · 种子 #{slot.world_seed} · 实际 GDP {fmt(slot.real_gdp)}</span>
                  </div>
                  <div className="save-slot-actions">
                    <Badge tone={slot.auto ? 'neutral' : 'accent'}>{slot.auto ? '自动' : '手动'}</Badge>
                    <Badge tone={slot.exact_conservation_ok ? 'positive' : 'negative'}>
                      {slot.exact_conservation_ok ? 'i128 ≡ 0' : '失衡'}
                    </Badge>
                    <Button variant="primary" disabled={busy} onClick={() => void restore(slot)}>
                      <RotateCcw size={13} /> 回溯
                    </Button>
                    <Button variant="ghost" className="icon-button" disabled={busy} aria-label="删除存档" onClick={() => void remove(slot.id)}>
                      <Trash2 size={14} />
                    </Button>
                  </div>
                </div>
              ))}
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  )
}
