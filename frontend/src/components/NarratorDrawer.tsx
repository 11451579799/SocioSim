import { Newspaper, Settings2, Sparkles, Square, Trash2, X } from 'lucide-react'
import { Fragment, useEffect, useId, useState } from 'react'
import type { ReactNode } from 'react'
import { getAiProvider } from '../lib/api'
import { fmt, pct, signed } from '../lib/format'
import {
  NARRATIVE_STYLE_PRESETS,
  narrativeStyleLabel,
  narrativeTriggerLabel,
  useNarrator,
} from '../lib/narrator'
import { useSession } from '../lib/store'
import type { AiProviderStatus, NarrativeEntry } from '../lib/types'
import { Badge, Banner, Button, Empty, Switch } from './ui'
import './NarratorDrawer.css'

function renderInlineBold(text: string): ReactNode[] {
  const parts = text.split(/(\*\*[^*]+\*\*)/g)
  return parts.map((part, index) => {
    if (part.startsWith('**') && part.endsWith('**') && part.length > 4) {
      return <strong key={index}>{part.slice(2, -2)}</strong>
    }
    return <Fragment key={index}>{part}</Fragment>
  })
}

function NarrativeMarkdown({ content }: { content: string }) {
  const lines = content.split(/\r?\n/)
  const blocks: ReactNode[] = []
  let listItems: string[] = []
  let keySeq = 0

  const flushList = () => {
    if (!listItems.length) return
    blocks.push(
      <ul key={`ul-${keySeq++}`}>
        {listItems.map((item, idx) => (
          <li key={idx}>{renderInlineBold(item)}</li>
        ))}
      </ul>,
    )
    listItems = []
  }

  for (const rawLine of lines) {
    const line = rawLine.trim()
    if (!line) {
      flushList()
      continue
    }
    if (line.startsWith('- ') || line.startsWith('* ')) {
      listItems.push(line.slice(2).trim())
      continue
    }
    flushList()
    if (line.startsWith('## ') || line.startsWith('### ')) {
      blocks.push(<h6 key={`h6-${keySeq++}`}>{renderInlineBold(line.replace(/^#{2,3}\s+/, ''))}</h6>)
    } else if (line.startsWith('# ')) {
      blocks.push(<h5 key={`h5-${keySeq++}`}>{renderInlineBold(line.slice(2).trim())}</h5>)
    } else {
      blocks.push(<p key={`p-${keySeq++}`}>{renderInlineBold(line)}</p>)
    }
  }
  flushList()
  return <div className="narrator-body">{blocks}</div>
}

function NarrativeCard({ entry }: { entry: NarrativeEntry }) {
  const styleText =
    entry.requestedStyle === 'hybrid_switch'
      ? `混合 → ${narrativeStyleLabel(entry.effectiveStyle)}`
      : narrativeStyleLabel(entry.effectiveStyle)

  return (
    <article className="narrator-card">
      <header className="narrator-card-head">
        <Badge tone={entry.trigger === 'major_event' ? 'accent' : entry.trigger === 'annual' ? 'positive' : 'neutral'}>
          {narrativeTriggerLabel(entry.trigger)}
        </Badge>
        <Badge>{styleText}</Badge>
        <Badge>
          T{entry.fromTick}–T{entry.toTick} · 第 {entry.simYear} 年
        </Badge>
        <Badge>{entry.model}</Badge>
        {entry.status === 'streaming' && <Badge tone="accent">生成中…</Badge>}
        {entry.status === 'error' && <Badge tone="negative">中断</Badge>}
        <span className="narrator-card-time">{entry.createdAt}</span>
      </header>

      {entry.events.length > 0 && (
        <div className="narrator-events">
          {entry.events.map((eventText, index) => (
            <span key={index} className="narrator-event-chip">
              {eventText}
            </span>
          ))}
        </div>
      )}

      {entry.metrics && (
        <div className="narrator-metrics">
          <span>
            实际 GDP <strong>{fmt(entry.metrics.real_gdp_end)}</strong> ({signed(entry.metrics.real_gdp_pct, 2, '%')})
          </span>
          <span>
            月均通胀 <strong>{signed(entry.metrics.mean_inflation_monthly * 100, 2, '%')}</strong>
          </span>
          <span>
            失业率 <strong>{pct(entry.metrics.unemployment_end)}</strong>
          </span>
          <span>
            短缺率 <strong>{pct(entry.metrics.shortage_end)}</strong>
          </span>
          <span>
            股指 <strong>{signed(entry.metrics.stock_pct, 2, '%')}</strong>
          </span>
        </div>
      )}

      {entry.content ? (
        <NarrativeMarkdown content={entry.content} />
      ) : entry.status === 'streaming' ? (
        <p className="arena-note">正在汇总当期宏观、部门与金融指标并撰写归因…</p>
      ) : null}

      {entry.error && <Banner>{entry.error}</Banner>}

      {entry.reasoning && (
        <details className="narrator-reasoning">
          <summary>模型推理过程</summary>
          <pre>{entry.reasoning}</pre>
        </details>
      )}
    </article>
  )
}

export function NarratorDrawer({
  open,
  onClose,
  onOpenProviders,
}: {
  open: boolean
  onClose: () => void
  onOpenProviders: () => void
}) {
  const snapshot = useSession((state) => state.snapshot)
  const {
    enabled,
    style,
    providerId,
    model,
    intervalMonths,
    eventTriggerEnabled,
    entries,
    streaming,
    error,
    setEnabled,
    setStyle,
    setProviderSelection,
    setIntervalMonths,
    setEventTriggerEnabled,
    clearEntries,
    cancel,
    triggerManual,
  } = useNarrator()
  const [intervalDraft, setIntervalDraft] = useState(String(intervalMonths))

  useEffect(() => {
    setIntervalDraft(String(intervalMonths))
  }, [intervalMonths])
  const [providerStatus, setProviderStatus] = useState<AiProviderStatus>()
  const modelListId = useId()

  useEffect(() => {
    let active = true
    const load = () => {
      void getAiProvider()
        .then((res) => {
          if (active) setProviderStatus(res)
        })
        .catch(() => undefined)
    }
    if (open) load()
    window.addEventListener('sociosim:providers-changed', load)
    return () => {
      active = false
      window.removeEventListener('sociosim:providers-changed', load)
    }
  }, [open])

  useEffect(() => {
    if (!open) return
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !event.defaultPrevented) {
        event.preventDefault()
        onClose()
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [open, onClose])

  if (!open) return null

  const profiles = providerStatus?.profiles ?? []
  const activeProfile = profiles.find((item) => item.id === providerStatus?.active_id)
  const selectedProfile = providerId
    ? profiles.find((item) => item.id === providerId)
    : activeProfile
  const modelChoices = selectedProfile?.models ?? []

  return (
    <div
      className="narrator-drawer-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="市场变化归因讲述"
      onClick={onClose}
    >
      <div className="narrator-drawer" onClick={(event) => event.stopPropagation()}>
        <header className="narrator-drawer-head">
          <div>
            <h3>
              <Newspaper size={18} aria-hidden /> 市场变化归因讲述
            </h3>
            <p>指定模型将市场波动原因以自然语言讲述；支持自定义定期触发频率与重大经济事件即时触发。</p>
          </div>
          <Button variant="ghost" aria-label="关闭市场归因抽屉" onClick={onClose}>
            <X size={16} />
          </Button>
        </header>

        <section className="narrator-config" aria-label="归因讲述配置">
          <div className="narrator-config-top">
            <div className="narrator-switch">
              <Switch
                id="narrator-auto-enabled"
                checked={enabled}
                onCheckedChange={setEnabled}
              />
              <label htmlFor="narrator-auto-enabled">
                自动触发（每 {intervalMonths} 月定期{eventTriggerEnabled ? ' + 重大经济事件' : ''}）
              </label>
            </div>
            <div className="narrator-actions">
              {streaming ? (
                <Button onClick={cancel}>
                  <Square size={13} aria-hidden /> 停止生成
                </Button>
              ) : (
                <Button
                  variant="primary"
                  disabled={!snapshot?.report_history.length}
                  onClick={() => triggerManual(snapshot)}
                >
                  <Sparkles size={14} aria-hidden /> 立即生成归因讲述
                </Button>
              )}
              <Button disabled={entries.length === 0 || streaming} onClick={clearEntries}>
                <Trash2 size={14} aria-hidden /> 清空记录
              </Button>
            </div>
          </div>

          <div className="narrator-frequency-row">
            <div className="narrator-freq-group">
              <span className="narrator-freq-label">定期触发频率</span>
              <div className="narrator-freq-presets" role="group" aria-label="定期触发频率预设">
                {[3, 6, 12, 24].map((months) => (
                  <button
                    key={months}
                    type="button"
                    className="narrator-freq-chip"
                    aria-pressed={intervalMonths === months}
                    disabled={!enabled}
                    onClick={() => setIntervalMonths(months)}
                  >
                    每{months}月
                  </button>
                ))}
              </div>
              <label className="narrator-freq-input">
                <span>自定义</span>
                <input
                  type="number"
                  min={1}
                  max={60}
                  step={1}
                  disabled={!enabled}
                  aria-label="自定义触发间隔月数"
                  value={intervalDraft}
                  onChange={(event) => {
                    const raw = event.currentTarget.value
                    setIntervalDraft(raw)
                    const parsed = Number(raw)
                    if (raw.trim() !== '' && Number.isFinite(parsed) && parsed >= 1) {
                      setIntervalMonths(parsed)
                    }
                  }}
                  onBlur={() => {
                    const parsed = Number(intervalDraft)
                    if (!intervalDraft.trim() || !Number.isFinite(parsed)) {
                      setIntervalDraft(String(intervalMonths))
                    } else {
                      setIntervalMonths(parsed)
                    }
                  }}
                />
                <span>月</span>
              </label>
            </div>

            <div className="narrator-switch narrator-event-switch">
              <Switch
                id="narrator-event-enabled"
                checked={eventTriggerEnabled}
                disabled={!enabled}
                onCheckedChange={setEventTriggerEnabled}
              />
              <label htmlFor="narrator-event-enabled">重大经济事件触发</label>
            </div>
          </div>

          <div className="narrator-model-grid">
            <label className="narrator-field">
              归因专用 API 接口
              <select
                value={providerId}
                onChange={(event) => {
                  const nextId = event.currentTarget.value
                  const nextProfile = nextId
                    ? profiles.find((item) => item.id === nextId)
                    : activeProfile
                  setProviderSelection(nextId, nextProfile?.model ?? '')
                }}
              >
                <option value="">
                  跟随当前激活接口{activeProfile ? `（${activeProfile.name}）` : ''}
                </option>
                {profiles.map((item) => (
                  <option key={item.id} value={item.id}>
                    {item.name}
                    {item.model ? ` · ${item.model}` : ''}
                  </option>
                ))}
              </select>
            </label>

            <label className="narrator-field">
              归因模型（可留空沿用接口默认模型）
              <input
                list={modelChoices.length > 0 ? modelListId : undefined}
                value={model}
                placeholder={selectedProfile?.model ? `默认：${selectedProfile.model}` : '输入或选择模型 ID'}
                onChange={(event) => setProviderSelection(providerId, event.currentTarget.value)}
              />
              {modelChoices.length > 0 && (
                <datalist id={modelListId}>
                  {modelChoices.map((id) => (
                    <option key={id} value={id} />
                  ))}
                </datalist>
              )}
            </label>

            <Button type="button" onClick={onOpenProviders}>
              <Settings2 size={14} aria-hidden /> 配置接口
            </Button>
          </div>

          <div className="narrator-style-grid" role="group" aria-label="讲述体裁预设">
            {NARRATIVE_STYLE_PRESETS.map((preset) => (
              <button
                key={preset.id}
                type="button"
                className="narrator-style-card"
                aria-pressed={style === preset.id}
                onClick={() => setStyle(preset.id)}
              >
                <strong>{preset.label}</strong>
                <span>{preset.description}</span>
              </button>
            ))}
          </div>
        </section>

        {!providerStatus?.configured && !selectedProfile?.configured && (
          <Banner>
            当前尚未配置可用 AI 接口。请点击右上「配置接口」添加 API 地址与模型，即可自动生成市场归因讲述。
          </Banner>
        )}

        {error && <Banner>{error}</Banner>}

        <div className="narrator-feed" tabIndex={0}>
          {entries.length === 0 ? (
            <Empty>
              推进模拟每 {intervalMonths} 月{eventTriggerEnabled ? '或发生外生冲击、重大指标突变' : ''}时将自动生成归因；也可点击上方「立即生成归因讲述」。
            </Empty>
          ) : (
            entries.map((entry) => <NarrativeCard key={entry.id} entry={entry} />)
          )}
        </div>
      </div>
    </div>
  )
}
