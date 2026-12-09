import type { ReactNode } from 'react'
import { fmt } from '../text'
import { ChartHead } from './ChartHead'

export interface Column {
  key: string
  label: string
  value: number
}

/** Vertical columns in plain HTML, for a short ordered series (decades):
 *  one colour, each column labelled with its value. */
export function Columns({ title, subtitle, columns, unit }: { title: string; subtitle?: ReactNode; columns: Column[]; unit: string }) {
  const top = Math.max(1, ...columns.map((c) => c.value))
  return (
    <figure className="panel chart">
      <ChartHead title={title} subtitle={subtitle} />
      {columns.length === 0 ? (
        <p className="muted small">None for these filters.</p>
      ) : (
        <ol className="columns" aria-label={title}>
          {columns.map((c) => (
            <li key={c.key} className="column" title={`${c.label}: ${fmt(c.value)} ${unit}`}>
              <span className="column-value">{fmt(c.value)}</span>
              <span className="column-track" aria-hidden="true">
                <span className="column-fill" style={{ height: `${(c.value / top) * 100}%` }} />
              </span>
              <span className="column-label">{c.label}</span>
            </li>
          ))}
        </ol>
      )}
    </figure>
  )
}
