import { useMemo, useRef, useState } from 'react'
import { Banner, Button, Empty, Panel } from '../components/ui'
import { errorMessage, query } from '../lib/store'
import type { SqlResult } from '../lib/types'

const presets = [
  ['宏观快照', 'SELECT tick, real_gdp, shortage_ratio, inflation_monthly\nFROM ticks\nORDER BY tick DESC\nLIMIT 24'],
  ['部类与利润', 'SELECT tick, general_profit_rate, occ, bottleneck\nFROM ticks\nORDER BY tick DESC\nLIMIT 24'],
  ['股指与气候', 'SELECT tick, stock_index, social_stability, carbon_temp\nFROM ticks\nORDER BY tick DESC\nLIMIT 24'],
  ['运行汇总', 'SELECT COUNT(*) AS months, AVG(real_gdp) AS avg_gdp,\n       AVG(unemployment_rate) AS avg_unemployment,\n       MAX(shortage_ratio) AS peak_shortage\nFROM ticks'],
]

function compareCells(left: string, right: string) {
  const a = left.trim()
  const b = right.trim()
  if (/^[+-]?\d+$/.test(a) && /^[+-]?\d+$/.test(b)) {
    const integerA = BigInt(a)
    const integerB = BigInt(b)
    return integerA < integerB ? -1 : Number(integerA > integerB)
  }
  if (a && b && Number.isFinite(Number(a)) && Number.isFinite(Number(b))) return Number(a) - Number(b)
  return left.localeCompare(right, 'zh-CN', { numeric: true })
}

export default function ArenaSql() {
  const editor = useRef<HTMLTextAreaElement>(null)
  const [sql, setSql] = useState(presets[0][1])
  const [sqlResult, setSqlResult] = useState<SqlResult>()
  const [sort, setSort] = useState<{ column: number; order: 1 | -1 }>()
  const [running, setRunning] = useState(false)
  const [problem, setProblem] = useState<string>()
  const rows = useMemo(() => {
    if (!sort) return sqlResult?.rows ?? []
    return [...(sqlResult?.rows ?? [])].sort((a, b) => sort.order * compareCells(a[sort.column] ?? '', b[sort.column] ?? ''))
  }, [sqlResult, sort])

  async function runSql() {
    if (running || !sql.trim()) return
    setRunning(true)
    setProblem(undefined)
    setSqlResult(undefined)
    try {
      setSqlResult(await query('/api/sql', { sql: sql.trim() }))
      setSort(undefined)
    } catch (error) {
      setProblem(errorMessage(error))
    } finally {
      setRunning(false)
    }
  }

  return <Panel title="DataFusion 56 SQL" subtitle="在 ticks 表查询主仿真的历史报告">
    <div className="arena-stack">
      <div className="arena-controls" role="group" aria-label="SQL 预设">
        {presets.map(([label, text]) => <Button key={label} onClick={() => {
          setSql(text)
          editor.current?.focus()
        }}>{label}</Button>)}
      </div>
      <label className="arena-field">SQL 查询
        <textarea ref={editor} rows={5} spellCheck={false} value={sql} onChange={(event) => setSql(event.currentTarget.value)} onKeyDown={(event) => {
          if (event.ctrlKey && event.key === 'Enter' && !event.nativeEvent.isComposing) {
            event.preventDefault()
            void runSql()
          }
        }} />
      </label>
      <div className="arena-controls">
        <Button variant="primary" disabled={running || !sql.trim()} onClick={() => void runSql()}>{running ? '查询中…' : '执行查询'}</Button>
        <kbd>Ctrl + Enter</kbd>
        {sqlResult && <output aria-live="polite">预览 {rows.length} 行{rows.length === 32 ? '（返回上限）' : ''}</output>}
      </div>
      {problem && <Banner>{problem}</Banner>}
      {sqlResult?.parquet_path && <p className="arena-note arena-path">{sqlResult.parquet_path}</p>}
      {sqlResult && (sqlResult.headers.length > 0 ? <div className="arena-table" tabIndex={0} role="region" aria-label="SQL 查询结果">
        <table aria-label="SQL 查询结果">
          <thead><tr>{sqlResult.headers.map((header, column) => {
            const direction = sort?.column === column ? (sort.order > 0 ? 'ascending' : 'descending') : 'none'
            return <th key={column} scope="col" aria-sort={direction}>
              <button type="button" onClick={() => setSort({ column, order: direction === 'ascending' ? -1 : 1 })}>
                {header} <span aria-hidden="true">{direction === 'ascending' ? '↑' : direction === 'descending' ? '↓' : ''}</span>
              </button>
            </th>
          })}</tr></thead>
          <tbody>{rows.map((row, rowIndex) => <tr key={rowIndex}>
            {sqlResult.headers.map((_, column) => <td key={column}>{row[column]}</td>)}
          </tr>)}</tbody>
        </table>
      </div> : <Empty>查询无可显示的列。</Empty>)}
    </div>
  </Panel>
}
