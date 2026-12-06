import { ArrowDown, ArrowRight, ArrowUpRight, Check, Copy } from 'lucide-react'
import { lazy, Suspense, useCallback, useEffect, useRef, useState } from 'react'
import type { HTMLAttributes, PointerEvent, ReactNode, RefObject } from 'react'
import { fmt, pct } from '../lib/format'
import { useSession } from '../lib/store'
import type { Workbench } from '../lib/store'
import type { StateSnapshotDto } from '../lib/types'
import { regimes } from '../views/ChaosConfig'
import { MagneticButton } from './MagneticButton'
import { SupplyMatrix } from './SupplyMatrix'
import { TOUR_CHAPTERS } from './tour-content'
import type { TourChapter } from './tour-content'
import { Empty } from './ui'
import './Tour.css'

const Chart = lazy(async () => {
  const [{ TerminalChart }] = await Promise.all([import('../views/TerminalChart'), import('../views/Terminal.css')])
  return { default: TerminalChart }
})
const Atlas = lazy(async () => {
  const [module] = await Promise.all([import('../views/SpatialMap'), import('../views/spatial.css')])
  return module
})

function regimeLabel(key: string, value: string | undefined): string {
  if (!value) return '—'
  const entry = (regimes as readonly (readonly [string, string, readonly (readonly [string, string])[]])[])
    .find(([groupKey]) => groupKey === key)
  const matched = entry?.[2].find(([optionKey]) => optionKey === value)
  return matched ? matched[1] : value
}

function canHoverMotion(): boolean {
  return typeof window !== 'undefined'
    && window.matchMedia('(hover: hover) and (prefers-reduced-motion: no-preference)').matches
}

function handleTiltMove<T extends HTMLElement>(event: PointerEvent<T>, maxDeg = 6) {
  if (event.pointerType !== 'mouse' || !canHoverMotion()) return
  const el = event.currentTarget
  const rect = el.getBoundingClientRect()
  if (rect.width <= 0 || rect.height <= 0) return
  const px = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width))
  const py = Math.min(1, Math.max(0, (event.clientY - rect.top) / rect.height))
  const rx = ((0.5 - py) * 2 * maxDeg).toFixed(2)
  const ry = ((px - 0.5) * 2 * maxDeg).toFixed(2)
  el.style.setProperty('--mx', `${(px * 100).toFixed(1)}%`)
  el.style.setProperty('--my', `${(py * 100).toFixed(1)}%`)
  el.style.setProperty('--rx', `${rx}deg`)
  el.style.setProperty('--ry', `${ry}deg`)
}

function handleTiltLeave<T extends HTMLElement>(event: PointerEvent<T>) {
  const el = event.currentTarget
  el.style.removeProperty('--rx')
  el.style.removeProperty('--ry')
  el.style.removeProperty('--mx')
  el.style.removeProperty('--my')
}

function TiltBox({ maxDeg = 6, className = '', children, ...props }: HTMLAttributes<HTMLDivElement> & {
  maxDeg?: number
  children: ReactNode
}) {
  return <div
    className={`tour-tilt ${className}`.trim()}
    onPointerMove={(e) => handleTiltMove(e, maxDeg)}
    onPointerLeave={handleTiltLeave}
    onPointerCancel={handleTiltLeave}
    {...props}
  >
    {children}
  </div>
}

function NearViewport({ children }: { children: ReactNode }) {
  const element = useRef<HTMLDivElement>(null)
  const [ready, setReady] = useState(false)
  useEffect(() => {
    const node = element.current
    if (!node) return
    const observer = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) return
      setReady(true)
      observer.disconnect()
    }, { rootMargin: '240px' })
    observer.observe(node)
    return () => observer.disconnect()
  }, [])
  return <div ref={element} className="tour-live">
    {ready ? <Suspense fallback={<div className="tour-live-placeholder" aria-hidden />}>{children}</Suspense> : <div className="tour-live-placeholder" aria-hidden />}
  </div>
}

function SourceList({ sources }: { sources: TourChapter['sources'] }) {
  const [copiedPath, setCopiedPath] = useState<string | null>(null)
  const timerRef = useRef<number | null>(null)

  useEffect(() => () => {
    if (timerRef.current !== null) window.clearTimeout(timerRef.current)
  }, [])

  const copyPath = useCallback((path: string) => {
    void navigator.clipboard?.writeText(path)
    setCopiedPath(path)
    if (timerRef.current !== null) window.clearTimeout(timerRef.current)
    timerRef.current = window.setTimeout(() => setCopiedPath(null), 1600)
  }, [])

  return <details className="tour-sources">
    <summary>
      <span>实现位置</span>
      <small>{sources.length} 个源码 / 文档入口</small>
    </summary>
    <ul className="tour-hover-group">
      {sources.map((src) => {
        const copied = copiedPath === src.path
        return <li key={src.path} className="tour-source-item">
          <button
            type="button"
            className="tour-source-btn"
            data-copied={copied || undefined}
            onClick={() => copyPath(src.path)}
            title="点击复制路径"
          >
            <span className="tour-source-meta">
              <code>{src.path}</code>
              <span>{src.note}</span>
            </span>
            <span className="tour-source-copy" aria-live="polite">
              {copied ? <><Check size={13} aria-hidden /> 已复制</> : <><Copy size={13} aria-hidden /> 复制</>}
            </span>
          </button>
        </li>
      })}
    </ul>
  </details>
}

function Chapter({ chapter, index, active, onExit, children }: {
  chapter: TourChapter
  index: number
  active: boolean
  onExit: (tab?: Workbench) => void
  children?: ReactNode
}) {
  return <section
    className="tour-chapter"
    id={`tour-${chapter.id}`}
    data-active={active || undefined}
    aria-labelledby={`tour-title-${chapter.id}`}
  >
    <div className="tour-lead">
      <span className="tour-index">{String(index + 1).padStart(2, '0')}</span>
      <h2 id={`tour-title-${chapter.id}`}>{chapter.title}</h2>
      <p>{chapter.summary}</p>
    </div>
    <div className="tour-body">
      <ul className="tour-principles tour-hover-group">
        {chapter.principles.map((item, cardIdx) => (
          <li
            key={item.title}
            className="tour-tilt tour-principle-card"
            tabIndex={0}
            onPointerMove={(e) => handleTiltMove(e, 7)}
            onPointerLeave={handleTiltLeave}
            onPointerCancel={handleTiltLeave}
          >
            <div className="tour-card-depth">
              <span className="tour-card-kicker">{String(index + 1).padStart(2, '0')}.{cardIdx + 1}</span>
              <h3>{item.title}</h3>
              <p>{item.body}</p>
            </div>
          </li>
        ))}
      </ul>
      {chapter.formula && <p className="tour-formula"><code>{chapter.formula}</code></p>}
      {children}
      <SourceList sources={chapter.sources} />
      {chapter.targets.length > 0 && <div className="button-row tour-targets">
        {chapter.targets.map((target, targetIdx) => (
          <MagneticButton
            key={`${target.tab}-${target.label}`}
            className={`button ${targetIdx === 0 ? 'button--default' : 'button--ghost'} tour-jump-btn`}
            onClick={() => onExit(target.tab)}
          >
            {target.label} <ArrowUpRight className="tour-jump-icon" size={15} aria-hidden />
          </MagneticButton>
        ))}
      </div>}
    </div>
  </section>
}

function TourHero({ snapshot, heading }: { snapshot: StateSnapshotDto | null; heading: RefObject<HTMLHeadingElement | null> }) {
  useEffect(() => { heading.current?.focus({ preventScroll: true }) }, [heading])
  return <section className="tour-hero" aria-labelledby="tour-heading">
    <div className="tour-hero-copy">
      <span className="tour-index">SocioSim / 导览模式 · 设计原理</span>
      <h1 id="tour-heading" ref={heading} tabIndex={-1}>从一笔账<br />到一整个经济体。</h1>
      <p>十个章节依次讲清设计目标、记账公理、生产结构、学派闭合、宏观口径、就业信贷、空间传染、信息迷雾、AI 对照与验证边界。每章都配有当前世界的实时读数。</p>
      <dl className="tour-facts tour-hover-group">
        <div className="tour-fact-item" tabIndex={0}><dt>12</dt><dd>行业部门</dd></div>
        <div className="tour-fact-item" tabIndex={0}><dt>30</dt><dd>连续政策原语</dd></div>
        <div className="tour-fact-item" tabIndex={0}><dt>0_i128</dt><dd>每月账本残差</dd></div>
        <div className="tour-fact-item" tabIndex={0}><dt>9</dt><dd>具名制度套件</dd></div>
      </dl>
      <a className="tour-start" href="#tour-purpose">
        <span>从设计目标开始</span>
        <ArrowDown className="tour-start-icon" size={16} aria-hidden />
      </a>
    </div>
    <TiltBox maxDeg={3.5} className="tour-hero-grid tour-hero-stage">
      {snapshot ? <SupplyMatrix compact sectors={snapshot.sectors} a_matrix={snapshot.a_matrix} /> : <Empty>正在读取 KLEMS 技术矩阵…</Empty>}
    </TiltBox>
  </section>
}

function LivePanel({ id, snapshot }: { id: string; snapshot: StateSnapshotDto | null }) {
  const report = snapshot?.latest_report
  const obs = snapshot?.latest_obs
  const ledger = snapshot?.ledger
  const balanced = Boolean(ledger?.exact_conservation_ok && ledger.net_financial_assets_raw === '0')

  switch (id) {
    case 'purpose':
      return <dl className="tour-stat-line tour-hover-group">
        <div tabIndex={0}><dt>世界种子</dt><dd>{snapshot ? snapshot.world_seed : '—'}</dd></div>
        <div tabIndex={0}><dt>当前月份</dt><dd>{snapshot ? `T${snapshot.tick}` : '—'}</dd></div>
        <div tabIndex={0}><dt>当前政策锚</dt><dd>{snapshot ? (snapshot.active_policy_anchor ?? '自定义') : '—'}</dd></div>
      </dl>
    case 'axioms':
      return <TiltBox maxDeg={4.5} className="tour-ledger" data-balanced={balanced}>
        <div className="tour-card-depth">
          <span>净金融资产严格核对</span>
          <strong>{ledger ? (balanced ? 'SFC ≡ 0_i128' : `SFC Δ ${ledger.net_financial_assets_raw}_i128`) : '等待世界快照'}</strong>
          <dl className="tour-hover-group">
            <div tabIndex={0}><dt>银行准备金</dt><dd>{fmt(ledger?.bank_reserves)}</dd></div>
            <div tabIndex={0}><dt>银行贷款总额</dt><dd>{fmt(ledger?.bank_loans_total)}</dd></div>
            <div tabIndex={0}><dt>累计核销</dt><dd>{fmt(ledger?.cumulative_npl_writeoffs)}</dd></div>
          </dl>
        </div>
      </TiltBox>
    case 'production':
      return <dl className="tour-stat-line tour-hover-group">
        <div tabIndex={0}><dt>一般利润率</dt><dd>{pct(report?.marxian.general_profit_rate)}</dd></div>
        <div tabIndex={0}><dt>价格—价值偏离</dt><dd>{pct(report?.marxian.price_value_deviation)}</dd></div>
        <div tabIndex={0}><dt>工资份额</dt><dd>{pct(report?.marxian.wage_share)}</dd></div>
      </dl>
    case 'closures': {
      const suiteLabel = snapshot
        ? (snapshot.physics_suites?.find((s) => s.id === snapshot.active_suite)?.label_zh
          ?? snapshot.active_suite
          ?? '自定义配置')
        : '—'
      const schoolLabel = snapshot
        ? (snapshot.economic_schools?.find((s) => s.id === snapshot.active_economic_school)?.label_zh
          ?? snapshot.active_economic_school
          ?? '自定义组合')
        : '—'
      const physics = snapshot?.world_physics
      return <>
        <dl className="tour-stat-line tour-hover-group">
          <div tabIndex={0}><dt>当前套件</dt><dd>{suiteLabel}</dd></div>
          <div tabIndex={0}><dt>经济方程</dt><dd>{schoolLabel}</dd></div>
        </dl>
        <dl className="tour-regimes tour-hover-group">
          <div tabIndex={0}><dt>工资形成</dt><dd>{regimeLabel('wage_regime', physics?.wage_regime)}</dd></div>
          <div tabIndex={0}><dt>价格形成</dt><dd>{regimeLabel('price_regime', physics?.price_regime)}</dd></div>
          <div tabIndex={0}><dt>信用供给</dt><dd>{regimeLabel('credit_regime', physics?.credit_regime)}</dd></div>
          <div tabIndex={0}><dt>预算约束</dt><dd>{regimeLabel('budget_constraint', physics?.budget_constraint)}</dd></div>
          <div tabIndex={0}><dt>技术演进</dt><dd>{regimeLabel('tech_regime', physics?.tech_regime)}</dd></div>
        </dl>
      </>
    }
    case 'macro':
      return <div className="tour-macro">
        <dl className="tour-stat-line tour-hover-group">
          <div tabIndex={0}><dt>实际 GDP</dt><dd>{fmt(report?.real_gdp)}</dd></div>
          <div tabIndex={0}><dt>名义增加值</dt><dd>{fmt(report?.nominal_gdp)}</dd></div>
          <div tabIndex={0}><dt>货币供应 M1</dt><dd>{fmt(report?.money_supply_m1)}</dd></div>
          <div tabIndex={0}><dt>CPI</dt><dd>{fmt(report?.cpi, 3)}</dd></div>
          <div tabIndex={0}><dt>股指 / 估值</dt><dd>{report ? `${fmt(report.finance.stock_index)} / ${fmt(report.finance.fundamental_value)}` : '—'}</dd></div>
        </dl>
        {snapshot && <NearViewport><div className="terminal"><Chart history={snapshot.report_history} range="ALL" /></div></NearViewport>}
      </div>
    case 'labor-credit':
      return <dl className="tour-stat-line tour-hover-group">
        <div tabIndex={0}><dt>失业率</dt><dd>{pct(report?.unemployment_rate)}</dd></div>
        <div tabIndex={0}><dt>短缺率</dt><dd>{pct(report?.shortage_ratio)}</dd></div>
        <div tabIndex={0}><dt>私人债务 / 年化 GDP</dt><dd>{pct(report?.private_debt_to_gdp_annual)}</dd></div>
      </dl>
    case 'spatial':
      return <div className="tour-spatial">
        {snapshot && <NearViewport><div className="spatial-workbench"><Atlas regions={snapshot.regions} corridors={snapshot.corridors} /></div></NearViewport>}
      </div>
    case 'fog': {
      const gapPct = (truth: number | undefined, reported: number | undefined) => {
        if (truth == null || reported == null || !Number.isFinite(truth) || !Number.isFinite(reported)) return '—'
        const diff = (reported - truth) * 100
        return `${diff > 0 ? '+' : ''}${fmt(diff, 2)} pp`
      }
      const gapNum = (truth: number | undefined, reported: number | undefined) => {
        if (truth == null || reported == null || !Number.isFinite(truth) || !Number.isFinite(reported)) return '—'
        const diff = reported - truth
        return `${diff > 0 ? '+' : ''}${fmt(diff, 2)}`
      }
      return <>
        <table className="tour-compare">
          <caption>导览为解释机制并排展示真实值；AI 决策者只能看到“公开报表”列。悬停任意行高亮偏差。</caption>
          <thead>
            <tr>
              <th scope="col">指标</th>
              <th scope="col">真实值（引擎内部）</th>
              <th scope="col">公开报表（决策者可见）</th>
              <th scope="col">汇报偏差</th>
            </tr>
          </thead>
          <tbody className="tour-hover-group">
            <tr tabIndex={0}>
              <th scope="row">失业率</th>
              <td>{pct(report?.unemployment_rate)}</td>
              <td>{pct(obs?.reported_unemployment_rate)}</td>
              <td className="tour-compare-gap">{gapPct(report?.unemployment_rate, obs?.reported_unemployment_rate)}</td>
            </tr>
            <tr tabIndex={0}>
              <th scope="row">名义 GDP</th>
              <td>{fmt(report?.nominal_gdp)}</td>
              <td>{fmt(obs?.reported_nominal_gdp)}</td>
              <td className="tour-compare-gap">{gapNum(report?.nominal_gdp, obs?.reported_nominal_gdp)}</td>
            </tr>
            <tr tabIndex={0}>
              <th scope="row">短缺率</th>
              <td>{pct(report?.shortage_ratio)}</td>
              <td>{pct(obs?.reported_shortage_ratio)}</td>
              <td className="tour-compare-gap">{gapPct(report?.shortage_ratio, obs?.reported_shortage_ratio)}</td>
            </tr>
          </tbody>
        </table>
        <dl className="tour-stat-line tour-hover-group">
          <div tabIndex={0}><dt>用电遥测</dt><dd>{fmt(obs?.telemetry_electricity_index)}</dd></div>
          <div tabIndex={0}><dt>货运遥测</dt><dd>{fmt(obs?.telemetry_freight_index)}</dd></div>
          <div tabIndex={0}><dt>政策可信度</dt><dd>{pct(obs?.policy_credibility)}</dd></div>
        </dl>
      </>
    }
    case 'governance':
      return <div className="tour-governance">
        <ol className="tour-hover-group">
          <li
            className="tour-tilt tour-gov-step"
            tabIndex={0}
            onPointerMove={(e) => handleTiltMove(e, 7)}
            onPointerLeave={handleTiltLeave}
            onPointerCancel={handleTiltLeave}
          >
            <div className="tour-card-depth">
              <span>01 · 输入</span>
              <strong>POMDP 观测</strong>
              <small>获取当期可见指标与遥测</small>
            </div>
          </li>
          <li
            className="tour-tilt tour-gov-step"
            tabIndex={0}
            onPointerMove={(e) => handleTiltMove(e, 7)}
            onPointerLeave={handleTiltLeave}
            onPointerCancel={handleTiltLeave}
          >
            <div className="tour-card-depth">
              <span>02 · 决策</span>
              <strong>工具调用</strong>
              <small>提出策略、稽查、试点与孪生 IRF</small>
            </div>
          </li>
          <li
            className="tour-tilt tour-gov-step"
            tabIndex={0}
            onPointerMove={(e) => handleTiltMove(e, 7)}
            onPointerLeave={handleTiltLeave}
            onPointerCancel={handleTiltLeave}
          >
            <div className="tour-card-depth">
              <span>03 · 核验</span>
              <strong>政策与对照</strong>
              <small>复核变更、净值、失效模式与轨迹</small>
            </div>
          </li>
        </ol>
      </div>
    default:
      return null
  }
}

export default function Tour({ onExit, heading }: {
  onExit: (tab?: Workbench) => void
  heading: RefObject<HTMLHeadingElement | null>
}) {
  const snapshot = useSession(state => state.snapshot)
  const mainRef = useRef<HTMLElement>(null)
  const navShellRef = useRef<HTMLDivElement>(null)
  const navLinksRef = useRef<Record<string, HTMLAnchorElement | null>>({})
  const [activeId, setActiveId] = useState<string>(TOUR_CHAPTERS[0].id)
  const [progress, setProgress] = useState(0)

  useEffect(() => {
    const root = mainRef.current
    if (!root) return
    const sections = Array.from(root.querySelectorAll<HTMLElement>('section.tour-chapter'))
    if (sections.length === 0) return

    const observer = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue
        const id = entry.target.id.replace(/^tour-/, '')
        if (id) setActiveId(id)
      }
    }, { root, rootMargin: '-40% 0px -55% 0px' })

    for (const section of sections) observer.observe(section)
    return () => observer.disconnect()
  }, [])

  useEffect(() => {
    const root = mainRef.current
    if (!root) return
    let frame = 0
    const update = () => {
      frame = 0
      const max = root.scrollHeight - root.clientHeight
      setProgress(max > 0 ? Math.min(1, Math.max(0, root.scrollTop / max)) : 0)
    }
    const onScroll = () => {
      if (!frame) frame = requestAnimationFrame(update)
    }
    update()
    root.addEventListener('scroll', onScroll, { passive: true })
    return () => {
      root.removeEventListener('scroll', onScroll)
      if (frame) cancelAnimationFrame(frame)
    }
  }, [])

  useEffect(() => {
    const shell = navShellRef.current
    const link = navLinksRef.current[activeId]
    if (!shell || !link) return
    const linkLeft = link.offsetLeft
    const linkRight = linkLeft + link.offsetWidth
    const viewLeft = shell.scrollLeft
    const viewRight = viewLeft + shell.clientWidth
    let nextLeft: number | null = null
    if (linkLeft < viewLeft) nextLeft = linkLeft
    else if (linkRight > viewRight) nextLeft = linkRight - shell.clientWidth
    if (nextLeft === null) return
    const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches
    shell.scrollTo({ left: Math.max(0, nextLeft), behavior: reduced ? 'auto' : 'smooth' })
  }, [activeId])

  return <main ref={mainRef} className="tour-scroll" aria-label="导览模式">
    <nav className="tour-index-nav" aria-label="导览章节">
      <div ref={navShellRef} className="shell tour-hover-group">
        {TOUR_CHAPTERS.map((chapter, index) => {
          const active = chapter.id === activeId
          return <a
            key={chapter.id}
            ref={(node) => { navLinksRef.current[chapter.id] = node }}
            href={`#tour-${chapter.id}`}
            aria-current={active ? 'true' : undefined}
            className={active ? 'is-active' : undefined}
          >
            <span>{String(index + 1).padStart(2, '0')}</span>{chapter.title}
          </a>
        })}
      </div>
      <div className="tour-progress" aria-hidden>
        <span style={{ transform: `scaleX(${progress})` }} />
      </div>
    </nav>
    <div className="shell tour-document">
      <TourHero snapshot={snapshot} heading={heading} />
      {TOUR_CHAPTERS.map((chapter, index) => (
        <Chapter key={chapter.id} chapter={chapter} index={index} active={chapter.id === activeId} onExit={onExit}>
          <LivePanel id={chapter.id} snapshot={snapshot} />
        </Chapter>
      ))}
      <footer className="tour-finish">
        <MagneticButton className="button button--primary tour-return" onClick={() => onExit()}>返回工作台模式 <ArrowRight size={18} aria-hidden /></MagneticButton>
      </footer>
    </div>
  </main>
}
