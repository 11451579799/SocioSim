import { useRef, useState } from 'react'
import { Badge, Banner, Button, Panel } from '../components/ui'
import { saveAiProvider } from '../lib/api'
import { errorMessage } from '../lib/store'
import type { AiProviderStatus } from '../lib/types'

export function AiProviderSettings({ provider, issue, onChange, onRetry }: {
  provider?: AiProviderStatus
  issue?: string
  onChange: (value: AiProviderStatus) => void
  onRetry: () => void
}) {
  const keyInput = useRef<HTMLInputElement>(null)
  const [pending, setPending] = useState(false)
  const [status, setStatus] = useState('')
  const [problem, setProblem] = useState('')

  async function save(baseUrl: string, model: string, clearKey: boolean) {
    const input = keyInput.current
    const apiKey = clearKey ? null : (input?.value.trim() || undefined)
    if (input) input.value = ''
    setPending(true)
    setProblem('')
    setStatus('')
    try {
      onChange(await saveAiProvider({ base_url: baseUrl, model, api_key: apiKey }))
      setStatus('配置已应用，从下一次 AI 请求生效。')
    } catch (error) {
      const message = errorMessage(error)
      setProblem(apiKey ? message.replaceAll(apiKey, '••••') : message)
    } finally {
      setPending(false)
    }
  }

  return <Panel className="arena-themed-panel" title="AI 提供方" subtitle="配置与 OpenAI 兼容的服务。AI 决策、接管和 AI 对照共用这一设置。"
    action={<Badge tone={provider?.configured ? 'positive' : undefined}>{provider?.configured ? '已配置' : '未配置'}</Badge>}>
    {issue && <Banner>{issue} <Button variant="ghost" onClick={onRetry}>重试</Button></Banner>}
    {provider && <form className="arena-stack" key={JSON.stringify(provider)} onSubmit={event => {
      event.preventDefault()
      const fields = new FormData(event.currentTarget)
      void save(String(fields.get('base_url') ?? '').trim(), String(fields.get('model') ?? '').trim(), false)
    }}>
      <div className="takeover-form provider-form">
        <label className="arena-field">Base URL<input name="base_url" type="url" defaultValue={provider.base_url} required
          placeholder="https://服务地址/v1" autoComplete="off" spellCheck={false} disabled={pending} /></label>
        <label className="arena-field">模型<input name="model" defaultValue={provider.model} required
          autoComplete="off" spellCheck={false} disabled={pending} /></label>
        <label className="arena-field">API Key<input ref={keyInput} type="password" autoComplete="new-password" disabled={pending}
          placeholder={provider.has_api_key ? '地址不变时，留空保留密钥' : '无需认证时留空'} /></label>
      </div>
      <div className="arena-controls">
        <Button type="submit" variant="primary" disabled={pending}>{pending ? '应用中…' : '应用配置'}</Button>
        {provider.has_api_key && <Button disabled={pending} onClick={() => void save(provider.base_url, provider.model, true)}>清除已保存的密钥</Button>}
      </div>
    </form>}
    {status && <p className="arena-note" role="status">{status}</p>}
    {problem && <Banner>{problem}</Banner>}
  </Panel>
}
