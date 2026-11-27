import { ArrowDown, ArrowRight, ArrowUpRight } from 'lucide-react'
import { lazy, Suspense, useEffect, useRef, useState } from 'react'
import type { ReactNode, RefObject } from 'react'
import { fmt } from '../lib/format'
import { useSession } from '../lib/store'
import type { Workbench } from '../lib/store'
import type { StateSnapshotDto } from '../lib/types'
import { MagneticButton } from './MagneticButton'
import { SupplyMatrix } from './SupplyMatrix'
import { Button, Empty } from './ui'
import './Tour.css'

const Chart = lazy(async () => {
  const [{ TerminalChart }] = await Promise.all([import('../views/TerminalChart'), import('../views/Terminal.css')])
  return { default: TerminalChart }
})
const Atlas = lazy(async () => {
  const [module] = await Promise.all([import('../views/SpatialMap'), import('../views/spatial.css')])
  return module
})

const chapters = [
  ['axioms', '公理闭合'],
  ['macro', 'SNA 宏观与可缩放 K 线'],
  ['spatial', '五区 3D 地形与万级传染'],
  ['governance', '硅基流动 AI 自主治理'],
] as const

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
    {ready ? <Suspense fallback={<Empty>正在加载实时图表…</Empty>}>{children}</Suspense> : <div className="tour-live-placeholder" aria-hidden />}
  </div>
}

function Chapter({ index, description, children }: { index: number; description: string; children: ReactNode }) {
  const [id, title] = chapters[index]
  return <section className="tour-chapter" id={`tour-${id}`} aria-labelledby={`tour-title-${id}`}>
    <div className="tour-lead">
      <span className="tour-index">{String(index + 1).padStart(2, '0')}</span>
      <h2 id={`tour-title-${id}`}>{title}</h2>
      <p>{description}</p>
    </div>
    {children}
  </section>
}

function TourHero({ snapshot, heading }: { snapshot: StateSnapshotDto | null; heading: RefObject<HTMLHeadingElement | null> }) {
  useEffect(() => { heading.current?.focus({ preventScroll: true }) }, [heading])
  return <section className="tour-hero" aria-labelledby="tour-heading">
    <div className="tour-hero-copy">
      <span className="tour-index">SocioSim / 导览模式</span>
      <h1 id="tour-heading" ref={heading} tabIndex={-1}>从一笔账<br />到一整个经济体。</h1>
      <p>沿着复式账本、价格时间序列与区域物流，观察政策如何传到企业和银行。</p>
      <a className="tour-start" href="#tour-axioms">从公理闭合开始 <ArrowDown size={16} aria-hidden /></a>
    </div>
    <div className="tour-hero-grid">
      {snapshot ? <SupplyMatrix compact sectors={snapshot.sectors} a_matrix={snapshot.a_matrix} /> : <Empty>正在读取 KLEMS 技术矩阵…</Empty>}
    </div>
  </section>
}

export default function Tour({ onExit, heading }: {
  onExit: (tab?: Workbench) => void
  heading: RefObject<HTMLHeadingElement | null>
}) {
  const snapshot = useSession(state => state.snapshot)
  const ledger = snapshot?.ledger
  const balanced = ledger?.exact_conservation_ok && ledger.net_financial_assets_raw === '0'
  const macro = snapshot?.latest_report
  return <main className="tour-scroll" aria-label="导览模式">
    <nav className="tour-index-nav" aria-label="导览章节">
      <div className="shell">{chapters.map(([id, title], index) =>
        <a key={id} href={`#tour-${id}`}><span>{String(index + 1).padStart(2, '0')}</span>{title}</a>)}</div>
    </nav>
    <div className="shell tour-document">
      <TourHero snapshot={snapshot} heading={heading} />
      <Chapter index={0} description="每笔交易在金融资产和负债两边同时记账。世界推进前，Rust 固定点账本逐项核对余额。">
        <div className="tour-ledger" data-balanced={Boolean(balanced)}>
          <span>净金融资产严格核对</span>
          <strong>{ledger ? (balanced ? 'SFC ≡ 0_i128' : `SFC Δ ${ledger.net_financial_assets_raw}_i128`) : '等待世界快照'}</strong>
          <dl>
            <div><dt>银行准备金</dt><dd>{fmt(ledger?.bank_reserves)}</dd></div>
            <div><dt>银行贷款总额</dt><dd>{fmt(ledger?.bank_loans_total)}</dd></div>
            <div><dt>累计核销</dt><dd>{fmt(ledger?.cumulative_npl_writeoffs)}</dd></div>
          </dl>
          <Button onClick={() => onExit('cockpit')}>打开国家账本 <ArrowUpRight size={15} aria-hidden /></Button>
        </div>
      </Chapter>
      <Chapter index={1} description="SNA 从名义增加值和实际产出的变化刻画增长。用鼠标滚轮缩放 BH98-EQI 季度 K 线，移动十字光标读取行情和月度指标。">
        <div className="tour-macro">
          <dl className="tour-stat-line">
            <div><dt>实际 GDP</dt><dd>{fmt(macro?.real_gdp)}</dd></div>
            <div><dt>名义增加值</dt><dd>{fmt(macro?.nominal_gdp)}</dd></div>
            <div><dt>货币供应 M1</dt><dd>{fmt(macro?.money_supply_m1)}</dd></div>
          </dl>
          {snapshot && <NearViewport><div className="terminal"><Chart history={snapshot.report_history} range="ALL" /></div></NearViewport>}
          <Button onClick={() => onExit('terminal')}>打开宏观行情 <ArrowUpRight size={15} aria-hidden /></Button>
        </div>
      </Chapter>
      <Chapter index={2} description="五区之间的运输走廊限制实物交付。中观传染实验用万级企业节点追查供货中断、发票逾期与银行减值。">
        <div className="tour-spatial">
          {snapshot && <NearViewport><div className="spatial-workbench"><Atlas regions={snapshot.regions} corridors={snapshot.corridors} /></div></NearViewport>}
          <div className="button-row">
            <Button onClick={() => onExit('spatial')}>打开空间与消融 <ArrowUpRight size={15} aria-hidden /></Button>
            <Button onClick={() => onExit('contagion')}>打开中观传染 <ArrowUpRight size={15} aria-hidden /></Button>
          </div>
        </div>
      </Chapter>
      <Chapter index={3} description="SiliconFlow 分配器从部分可见的经济观测出发，调用政策与审计工具。将自主治理轨迹与 HiGHS OGAS、市场基准的隔离推演并排比较。">
        <div className="tour-governance">
          <ol>
            <li><span>输入</span><strong>POMDP 观测</strong><small>获取当期可见指标</small></li>
            <li><span>决策</span><strong>工具调用</strong><small>提出策略、稽查与试点</small></li>
            <li><span>核验</span><strong>政策与对照</strong><small>复核变更、净值与轨迹</small></li>
          </ol>
          <Button onClick={() => onExit('arena')}>打开竞技与回溯 <ArrowUpRight size={15} aria-hidden /></Button>
        </div>
      </Chapter>
      <footer className="tour-finish">
        <MagneticButton className="button button--primary tour-return" onClick={() => onExit()}>返回工作台模式 <ArrowRight size={18} aria-hidden /></MagneticButton>
      </footer>
    </div>
  </main>
}
