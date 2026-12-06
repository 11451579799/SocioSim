import { ChevronDown } from 'lucide-react'
import { useEffect, useId, useRef, useState } from 'react'
import { Badge, Banner, Button, Panel } from '../components/ui'
import { deleteAiProvider, fetchAiProviderModels, saveAiProvider, selectAiProvider } from '../lib/api'
import { errorMessage } from '../lib/store'
import type { AiProviderProfile, AiProviderStatus } from '../lib/types'

export function AiProviderSettings({ provider, issue, onChange, onRetry }: {
  provider?: AiProviderStatus
  issue?: string
  onChange: (value: AiProviderStatus) => void
  onRetry: () => void
}) {
  const keyInput = useRef<HTMLInputElement>(null)
  const comboRef = useRef<HTMLDivElement>(null)
  const modelListId = useId()
  const [pending, setPending] = useState(false)
  const [fetchingModels, setFetchingModels] = useState(false)
  const [status, setStatus] = useState('')
  const [problem, setProblem] = useState('')
  const [creatingNew, setCreatingNew] = useState(false)
  const [draftId, setDraftId] = useState<string | undefined>()
  const [name, setName] = useState('')
  const [baseUrl, setBaseUrl] = useState('')
  const [model, setModel] = useState('')
  const [models, setModels] = useState<string[]>([])
  const [modelMenuOpen, setModelMenuOpen] = useState(false)
  const [modelFilterActive, setModelFilterActive] = useState(false)

  const profiles = provider?.profiles ?? []
  const activeProfile = profiles.find(item => item.id === provider?.active_id)
  const editingProfile = draftId ? profiles.find(item => item.id === draftId) : undefined

  function loadProfile(profile?: AiProviderProfile) {
    setDraftId(profile?.id)
    setName(profile?.name ?? '')
    setBaseUrl(profile?.base_url ?? '')
    setModel(profile?.model ?? '')
    setModels(profile?.models ?? [])
    setModelMenuOpen(false)
    setModelFilterActive(false)
    if (keyInput.current) keyInput.current.value = ''
  }

  useEffect(() => {
    if (!modelMenuOpen) return
    const onPointerDown = (event: PointerEvent) => {
      if (comboRef.current && !comboRef.current.contains(event.target as Node)) {
        setModelMenuOpen(false)
      }
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        setModelMenuOpen(false)
      }
    }
    window.addEventListener('pointerdown', onPointerDown)
    window.addEventListener('keydown', onKeyDown)
    return () => {
      window.removeEventListener('pointerdown', onPointerDown)
      window.removeEventListener('keydown', onKeyDown)
    }
  }, [modelMenuOpen])

  useEffect(() => {
    if (!provider || creatingNew) return
    loadProfile(activeProfile)
  }, [provider, activeProfile, creatingNew])

  function startNewProfile() {
    setCreatingNew(true)
    setProblem('')
    setStatus('')
    loadProfile(undefined)
  }

  async function selectProfile(profile: AiProviderProfile) {
    setProblem('')
    setStatus('')
    if (profile.id === provider?.active_id) {
      setCreatingNew(false)
      loadProfile(profile)
      return
    }
    setPending(true)
    try {
      const next = await selectAiProvider(profile.id)
      setCreatingNew(false)
      onChange(next)
      window.dispatchEvent(new Event('sociosim:providers-changed'))
      setStatus(`已切换至接口「${profile.name}」。`)
    } catch (error) {
      setProblem(errorMessage(error))
    } finally {
      setPending(false)
    }
  }

  async function save(clearKey: boolean) {
    const input = keyInput.current
    const apiKey = clearKey ? null : (input?.value.trim() || undefined)
    if (input) input.value = ''
    setPending(true)
    setProblem('')
    setStatus('')
    try {
      const next = await saveAiProvider({
        id: draftId,
        name: name.trim() || undefined,
        base_url: baseUrl.trim(),
        model: model.trim(),
        api_key: apiKey,
        models,
      })
      setCreatingNew(false)
      onChange(next)
      window.dispatchEvent(new Event('sociosim:providers-changed'))
      setStatus('配置已应用，从下一次 AI 请求生效。')
    } catch (error) {
      const message = errorMessage(error)
      setProblem(apiKey ? message.replaceAll(apiKey, '••••') : message)
    } finally {
      setPending(false)
    }
  }

  async function fetchModels() {
    const trimmedUrl = baseUrl.trim()
    if (!trimmedUrl && !draftId) {
      setProblem('请先填写 Base URL 再获取模型列表。')
      return
    }
    const typedKey = keyInput.current?.value.trim() || undefined
    setFetchingModels(true)
    setProblem('')
    setStatus('')
    try {
      const result = await fetchAiProviderModels({
        id: draftId,
        base_url: trimmedUrl || undefined,
        api_key: typedKey,
      })
      setModels(result.models)
      if (!model.trim() && result.models.length > 0) {
        setModel(result.models[0])
      }
      onChange(result.provider)
      window.dispatchEvent(new Event('sociosim:providers-changed'))
      setStatus(
        result.models.length > 0
          ? `已获取 ${result.models.length} 个可用模型，可从下拉列表选择或手动输入。`
          : '接口未返回模型列表，可手动输入模型名称。',
      )
    } catch (error) {
      const message = errorMessage(error)
      setProblem(typedKey ? message.replaceAll(typedKey, '••••') : message)
    } finally {
      setFetchingModels(false)
    }
  }

  async function removeProfile() {
    if (!draftId) return
    setPending(true)
    setProblem('')
    setStatus('')
    try {
      const next = await deleteAiProvider(draftId)
      setCreatingNew(false)
      onChange(next)
      window.dispatchEvent(new Event('sociosim:providers-changed'))
      setStatus('已删除该接口配置。')
    } catch (error) {
      setProblem(errorMessage(error))
    } finally {
      setPending(false)
    }
  }

  const busy = pending || fetchingModels
  const query = model.trim().toLowerCase()
  const filteredModels =
    modelFilterActive && query
      ? models.filter((id) => id.toLowerCase().includes(query))
      : models

  return <Panel className="arena-themed-panel" title="AI 提供方" subtitle="配置与 OpenAI 兼容的服务，支持保存多个接口并自动获取模型列表。AI 决策、接管和 AI 对照共用当前激活接口。"
    action={<Badge tone={provider?.configured ? 'positive' : undefined}>{provider?.configured ? '已配置' : '未配置'}</Badge>}>
    {issue && <Banner>{issue} <Button variant="ghost" onClick={onRetry}>重试</Button></Banner>}
    {provider && <div className="arena-stack">
      <div className="provider-profiles arena-segment" role="group" aria-label="已保存的 API 接口">
        {profiles.map(item => <Button key={item.id} disabled={busy}
          aria-pressed={!creatingNew && item.id === provider.active_id}
          onClick={() => void selectProfile(item)}>
          {item.name}{item.model ? ` · ${item.model}` : ''}
        </Button>)}
        <Button disabled={busy} aria-pressed={creatingNew} onClick={startNewProfile}>+ 新增接口</Button>
      </div>
      <form className="arena-stack" onSubmit={event => {
        event.preventDefault()
        void save(false)
      }}>
        <div className="takeover-form provider-form">
          <label className="arena-field">接口名称<input value={name} onChange={event => setName(event.currentTarget.value)}
            placeholder="例如 DeepSeek / OpenAI / Ollama" autoComplete="off" spellCheck={false} disabled={busy} /></label>
          <label className="arena-field">Base URL<input type="url" value={baseUrl} onChange={event => setBaseUrl(event.currentTarget.value)}
            required placeholder="https://服务地址/v1" autoComplete="off" spellCheck={false} disabled={busy} /></label>
          <label className="arena-field">API Key<input ref={keyInput} type="password" autoComplete="new-password" disabled={busy}
            placeholder={editingProfile?.has_api_key ? '地址不变时，留空保留密钥' : '无需认证时留空'} /></label>
          <div className="arena-field provider-model-field">
            <label htmlFor={`${modelListId}-input`}>模型</label>
            <div className="provider-model-row">
              <div
                ref={comboRef}
                className={`provider-model-combo${models.length > 0 ? ' has-options' : ''}`}
              >
                <input
                  id={`${modelListId}-input`}
                  role="combobox"
                  aria-expanded={modelMenuOpen && models.length > 0}
                  aria-controls={models.length > 0 ? modelListId : undefined}
                  aria-autocomplete="list"
                  value={model}
                  onFocus={() => {
                    if (models.length > 0 && !busy) {
                      setModelFilterActive(false)
                      setModelMenuOpen(true)
                    }
                  }}
                  onChange={event => {
                    setModel(event.currentTarget.value)
                    setModelFilterActive(true)
                    if (models.length > 0) setModelMenuOpen(true)
                  }}
                  required
                  placeholder="输入或从列表选择模型"
                  autoComplete="off"
                  spellCheck={false}
                  disabled={busy}
                />
                {models.length > 0 && (
                  <button
                    type="button"
                    className="provider-model-toggle"
                    aria-label="展开或收起已获取的模型列表"
                    disabled={busy}
                    onClick={() => {
                      setModelFilterActive(false)
                      setModelMenuOpen(open => !open)
                    }}
                  >
                    <ChevronDown size={15} aria-hidden />
                  </button>
                )}
                {modelMenuOpen && models.length > 0 && (
                  <div id={modelListId} className="provider-model-menu" role="listbox" aria-label="可用模型">
                    {filteredModels.length > 0 ? (
                      filteredModels.map(id => (
                        <button
                          key={id}
                          type="button"
                          role="option"
                          className="provider-model-option"
                          aria-selected={id === model}
                          onClick={() => {
                            setModel(id)
                            setModelFilterActive(false)
                            setModelMenuOpen(false)
                          }}
                        >
                          {id}
                        </button>
                      ))
                    ) : (
                      <div className="provider-model-empty">无匹配模型，将直接使用当前输入值</div>
                    )}
                  </div>
                )}
              </div>
              <Button type="button" disabled={busy} onClick={() => void fetchModels()}>
                {fetchingModels ? '获取中…' : '获取模型列表'}
              </Button>
            </div>
          </div>
        </div>
        <div className="arena-controls">
          <Button type="submit" variant="primary" disabled={busy}>
            {pending ? '应用中…' : creatingNew ? '保存并启用新接口' : '应用配置'}
          </Button>
          {editingProfile?.has_api_key && <Button type="button" disabled={busy} onClick={() => void save(true)}>清除已保存的密钥</Button>}
          {editingProfile && <Button type="button" disabled={busy} onClick={() => void removeProfile()}>删除此接口</Button>}
        </div>
      </form>
    </div>}
    {status && <p className="arena-note" role="status">{status}</p>}
    {problem && <Banner>{problem}</Banner>}
  </Panel>
}
