import type { ReactNode } from 'react'
import { fmt } from '../text'
import { ChartHead } from './ChartHead'
import { Legend, type Series } from './Legend'

export interface StackedRow {
  key: string
  label: string
  /** One value per series, in series order. */
  values: number[]
  /** Text at the end of the row; defaults to the sum. */
  valueText?: string
  onSelect?: () => void
  selected?: boolean
}

interface Props {
  title: string
  subtitle?: ReactNode
  controls?: ReactNode
  series: Series[]
  rows: StackedRow[]
  actionHint?: string
}

/** Horizontal stacked bars, one per row, on a common scale; a legend names
 *  the series and every row's tooltip lists its values. */
export function StackedRows({ title, subtitle, controls, series, rows, actionHint }: Props) {
  const top = Math.max(1, ...rows.map((r) => r.values.reduce((a, b) => a + b, 0)))
  // Series with no firms in any row stay out of the bars and the legend.
  const used = series.map((_, i) => rows.some((r) => r.values[i] > 0))
  return (
    <figure className="panel chart">
      <ChartHead title={title} subtitle={subtitle} controls={controls} />
      {rows.length === 0 ? (
        <p className="muted small">None for these filters.</p>
      ) : (
        <>
          <Legend items={series.filter((_, i) => used[i])} />
          <ul className="bars-list">
            {rows.map((r) => {
              const sum = r.values.reduce((a, b) => a + b, 0)
              const detail = series
                .map((s, i) => (used[i] ? `${s.label} ${fmt(r.values[i])}` : null))
                .filter(Boolean)
                .join(', ')
              const shown = r.valueText ?? fmt(sum)
              const body = (
                <>
                  <span className="bar-label">{r.label}</span>
                  <span className="bar-track" aria-hidden="true">
                    <span className="stack" style={{ width: `${(sum / top) * 100}%` }}>
                      {r.values.map((v, i) =>
                        v > 0 ? <span key={series[i].key} className="stack-seg" style={{ flexGrow: v, background: series[i].color }} /> : null,
                      )}
                    </span>
                  </span>
                  <span className="bar-value">{shown}</span>
                </>
              )
              const text = `${r.label}: ${detail}`
              return (
                <li key={r.key}>
                  {r.onSelect ? (
                    <button
                      type="button"
                      className={r.selected ? 'bar bar-button bar-selected' : 'bar bar-button'}
                      onClick={r.onSelect}
                      aria-pressed={r.selected}
                      aria-label={`${text}${actionHint ? `. ${actionHint}` : ''}`}
                      title={`${text}${actionHint ? ` · ${actionHint}` : ''}`}
                    >
                      {body}
                    </button>
                  ) : (
                    <div className="bar" title={text} aria-label={text} role="group">
                      {body}
                    </div>
                  )}
                </li>
              )
            })}
          </ul>
        </>
      )}
    </figure>
  )
}
