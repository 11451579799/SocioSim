import { AnimatePresence, motion } from 'motion/react'
import { FileJson2 } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'
import type { ScenarioImportRequest } from '../lib/api'
import { EASE_FLUID, SPRING_FLUID } from '../lib/morph'
import { errorMessage, mutate, notify } from '../lib/store'
import './ScenarioDropOverlay.css'

const MAX_SCENARIO_BYTES = 2 * 1024 * 1024

function hasDraggedFiles(event: DragEvent): boolean {
  const dt = event.dataTransfer
  if (!dt) return false
  if (dt.types && Array.from(dt.types).includes('Files')) return true
  return (dt.files?.length ?? 0) > 0
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

/**
 * Invisible-by-default global file drop target for SocioSim scenario JSON files.
 * Renders zero DOM nodes unless the user is actively dragging a file over the viewport.
 */
export function ScenarioDropOverlay({ disabled = false }: { disabled?: boolean }) {
  const [dragging, setDragging] = useState(false)
  const [importing, setImporting] = useState(false)
  const [hintName, setHintName] = useState<string | null>(null)
  const depthRef = useRef(0)

  const resetDrag = useCallback(() => {
    depthRef.current = 0
    setDragging(false)
    setHintName(null)
  }, [])

  const importFile = useCallback(async (file: File) => {
    const lower = file.name.toLowerCase()
    if (!lower.endsWith('.json') && file.type !== 'application/json') {
      notify(`仅支持导入 .json 剧本文件（当前：${file.name}）`, 'error')
      return
    }
    if (file.size > MAX_SCENARIO_BYTES) {
      notify('剧本文件超过 2 MB 上限', 'error')
      return
    }

    let parsed: unknown
    try {
      const text = await file.text()
      parsed = JSON.parse(text)
    } catch (err) {
      notify(`剧本 JSON 解析失败：${errorMessage(err)}`, 'error')
      return
    }

    if (!isPlainObject(parsed)) {
      notify('剧本 JSON 顶层必须是对象（{ ... }）', 'error')
      return
    }

    // Friendly guard if user drops a SocioSim-Bench summary.json instead of a world scenario
    if ('leaderboard' in parsed && 'config' in parsed && !('initial_shock' in parsed) && !('scheduled_shocks' in parsed)) {
      notify('检测到 Benchmark 汇总文件，请在「竞技与回溯 → Benchmark 天梯」中导入', 'info')
      return
    }

    const payload: ScenarioImportRequest = { ...(parsed as ScenarioImportRequest) }
    if (typeof payload.name !== 'string' || !payload.name.trim()) {
      payload.name = file.name.replace(/\.json$/i, '')
    }

    setImporting(true)
    try {
      await mutate('/api/scenario/import', payload)
    } catch {
      // mutate() already reports the server error toast
    } finally {
      setImporting(false)
    }
  }, [])

  useEffect(() => {
    if (disabled) {
      resetDrag()
      return
    }

    const onDragEnter = (event: DragEvent) => {
      if (!hasDraggedFiles(event)) return
      event.preventDefault()
      depthRef.current += 1
      if (depthRef.current === 1) {
        const item = event.dataTransfer?.items?.[0]
        setHintName(item?.kind === 'file' ? 'SCENARIO · JSON' : null)
        setDragging(true)
      }
    }

    const onDragOver = (event: DragEvent) => {
      if (!hasDraggedFiles(event)) return
      event.preventDefault()
      if (event.dataTransfer) {
        event.dataTransfer.dropEffect = 'copy'
      }
    }

    const onDragLeave = (event: DragEvent) => {
      if (depthRef.current <= 0) return
      depthRef.current -= 1
      if (depthRef.current <= 0 || (event.clientX === 0 && event.clientY === 0)) {
        resetDrag()
      }
    }

    const onDrop = (event: DragEvent) => {
      if (!hasDraggedFiles(event)) return
      event.preventDefault()
      const file = event.dataTransfer?.files?.[0]
      resetDrag()
      if (file) {
        void importFile(file)
      }
    }

    const onEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && depthRef.current > 0) resetDrag()
    }

    window.addEventListener('dragenter', onDragEnter)
    window.addEventListener('dragover', onDragOver)
    window.addEventListener('dragleave', onDragLeave)
    window.addEventListener('drop', onDrop)
    window.addEventListener('blur', resetDrag)
    window.addEventListener('keydown', onEscape)
    return () => {
      window.removeEventListener('dragenter', onDragEnter)
      window.removeEventListener('dragover', onDragOver)
      window.removeEventListener('dragleave', onDragLeave)
      window.removeEventListener('drop', onDrop)
      window.removeEventListener('blur', resetDrag)
      window.removeEventListener('keydown', onEscape)
    }
  }, [disabled, importFile, resetDrag])

  const visible = dragging || importing

  return (
    <AnimatePresence>
      {visible && (
        <motion.div
          className="scenario-drop-overlay"
          role="status"
          aria-live="polite"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.16, ease: EASE_FLUID }}
        >
          <motion.div
            className="scenario-drop-frame"
            initial={{ opacity: 0, scale: 0.96, y: 8 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.97, y: 4 }}
            transition={SPRING_FLUID}
          >
            <span className="scenario-drop-corner tl" aria-hidden />
            <span className="scenario-drop-corner tr" aria-hidden />
            <span className="scenario-drop-corner bl" aria-hidden />
            <span className="scenario-drop-corner br" aria-hidden />

            <div className="scenario-drop-icon" aria-hidden>
              <FileJson2 size={28} strokeWidth={1.6} />
            </div>
            <div className="scenario-drop-eyebrow">
              {importing ? 'IMPORTING SCENARIO' : (hintName ?? 'SCENARIO · JSON')}
            </div>
            <div className="scenario-drop-title">
              {importing ? '正在载入剧本并验证 SFC 守恒…' : '松开以导入剧本'}
            </div>
            <div className="scenario-drop-sub">
              支持随机种子、制度套件、政策补丁与多阶段冲击时间轴 · 导入前自动保留回溯存档
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  )
}
