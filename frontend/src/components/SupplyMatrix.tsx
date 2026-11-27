import { useRef, useState } from 'react'
import type { CSSProperties, KeyboardEvent } from 'react'
import { Badge, Empty, Panel } from './ui'
import { fmt } from '../lib/format'
import type { StateSnapshotDto } from '../lib/types'
import './SupplyMatrix.css'

export function SupplyMatrix({ sectors, a_matrix: matrix, compact = false }: Pick<StateSnapshotDto, 'sectors' | 'a_matrix'> & { compact?: boolean }) {
  type Cell = readonly [source: number, target: number]
  const [selected, setSelected] = useState<Cell>([0, 0])
  const [pointer, setPointer] = useState<Cell>()
  const [focus, setFocus] = useState<Cell>()
  const [source, target] = pointer ?? focus ?? selected
  const table = useRef<HTMLTableElement>(null)
  const ceiling = Math.max(.0001, ...matrix.flat())
  const codes = sectors.map((_, index) => String(index + 1).padStart(2, '0'))

  function move(event: KeyboardEvent, cell: Cell) {
    const direction: Record<string, Cell> = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] }
    const offset = direction[event.key]
    if (!offset) return
    event.preventDefault()
    const [row, col] = cell.map((axis, i) => Math.max(0, Math.min(sectors.length - 1, axis + offset[i])))
    setPointer(undefined)
    table.current?.querySelector<HTMLButtonElement>(`[data-cell="${row}:${col}"]`)?.focus()
  }

  const choices = sectors.map(({ name_zh }, i) => <option key={i} value={i}>{String(i + 1).padStart(2, '0')} · {name_zh}</option>)
  return <Panel title="KLEMS 技术矩阵" subtitle="每单位目标部门产出所需的直接投入" action={<Badge>{sectors.length} × {sectors.length}</Badge>}>
    {sectors.length && matrix.length ? <>
      <div className="matrix-scroll">
        <table ref={table} className="klems-matrix" data-compact={compact} data-keyboard-scope
          onPointerLeave={() => setPointer(undefined)}
          onBlur={event => { if (!event.currentTarget.contains(event.relatedTarget)) setFocus(undefined) }}>
          <caption>投入部门 ↓ / 产出部门 →</caption>
          <thead><tr><td />{codes.map((code, col) => <th key={code} scope="col" data-cross={col === target} title={sectors[col].name_zh}>{code}</th>)}</tr></thead>
          <tbody>{codes.map((code, row) => <tr key={code}>
            <th scope="row" data-cross={row === source} title={sectors[row].name_zh}>{code}</th>
            {codes.map((column, col) => {
              const value = matrix[row]?.[col] ?? 0
              const pinned = selected[0] === row && selected[1] === col
              const active = row === source && col === target
              const cursor = focus ? focus[0] === row && focus[1] === col : pinned
              const upstream = value > 0 && col === source
              const downstream = value > 0 && row === target
              return <td key={column}>
                <button type="button" tabIndex={cursor ? 0 : -1}
                  data-cell={`${row}:${col}`} data-cross={row === source || col === target} data-active={active} data-upstream={upstream} data-downstream={downstream}
                  aria-pressed={pinned} aria-label={`${sectors[row].name_zh}至${sectors[col].name_zh}，系数 ${fmt(value, 4)}`}
                  style={{ '--coefficient': `${Math.sqrt(Math.max(0, value) / ceiling) * 100}%` } as CSSProperties}
                  onPointerEnter={() => setPointer([row, col])} onFocus={() => setFocus([row, col])}
                  onKeyDown={event => move(event, [row, col])} onClick={() => setSelected([row, col])} />
              </td>
            })}
          </tr>)}</tbody>
        </table>
      </div>
      <div className="matrix-guide">
        <div className="matrix-neighbors" aria-label="供需关系"><span>投入方的上游</span><span>产出方的下游</span></div>
        <div className="matrix-scale" aria-label="直接投入系数色阶"><span>0</span><i /><span>{fmt(ceiling, 3)}</span></div>
      </div>
      <output className="matrix-readout">{sectors[source]?.name_zh} → {sectors[target]?.name_zh} <strong>{fmt(matrix[source]?.[target], 4)}</strong></output>
      {!compact && <div className="spatial-cell-detail">
        <label className="form-field">投入部门<select value={selected[0]} onChange={(event) => setSelected([Number(event.target.value), selected[1]])}>{choices}</select></label>
        <label className="form-field">产出部门<select value={selected[1]} onChange={(event) => setSelected([selected[0], Number(event.target.value)])}>{choices}</select></label>
      </div>}
    </> : <Empty>当前快照缺少投入产出矩阵。</Empty>}
  </Panel>
}


