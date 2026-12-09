import type { ReactNode } from 'react'
import { ChartHead } from './ChartHead'

export interface Bar {
  key: string
  label: string
  value: number
  /** Shown instead of the value, e.g. "62%". */
  valueText?: string
  /** A secondary label after the value, e.g. "~2,535 staff, seed estimate". */
  note?: string
  /** Set to make the bar a button (applies a filter). */
  onSelect?: () => void
  selected?: boolean
}

interface Props {
  title: string
  /** A line under the title (what is measured, caveats). */
  subtitle?: ReactNode
  /** Controls beside the title (e.g. the measure switch). */
  controls?: ReactNode
  bars: Bar[]
  /** Shown instead of the bars when there are none. */
  empty?: string
  /** Bar length is value / max; defaults to the largest value. */
  max?: number
  /** For screen readers: what clicking a bar does. */
  actionHint?: string
}

/** A horizontal bar chart in plain HTML: one series, so one colour and no
 *  legend; every bar is direct-labelled with its value, which also makes it
 *  its own table view. */
export function Bars({ title, subtitle, controls, bars, empty, max, actionHint }: Props) {
  const top = max ?? Math.max(1, ...bars.map((b) => b.value))
  return (
    <figure className="panel bars">
      <ChartHead title={title} subtitle={subtitle} controls={controls} />
      {bars.length === 0 ? (
        <p className="muted small">{empty ?? 'None for these filters.'}</p>
      ) : (
        <ul className="bars-list">
          {bars.map((b) => {
            const pct = `${Math.max(0, Math.min(100, (b.value / top) * 100))}%`
            const value = b.valueText ?? b.value.toLocaleString('en-GB')
            const shown = b.note ? `${value} · ${b.note}` : value
            const body = (
              <>
                <span className="bar-label">{b.label}</span>
                <span className="bar-track" aria-hidden="true">
                  <span className="bar-fill" style={{ width: pct }} />
                </span>
                <span className="bar-value">
                  {value}
                  {b.note && <span className="bar-note"> · {b.note}</span>}
                </span>
              </>
            )
            return (
              <li key={b.key}>
                {b.onSelect ? (
                  <button
                    type="button"
                    className={b.selected ? 'bar bar-button bar-selected' : 'bar bar-button'}
                    onClick={b.onSelect}
                    aria-pressed={b.selected}
                    aria-label={`${b.label}: ${shown}${actionHint ? `. ${actionHint}` : ''}`}
                    title={`${b.label}: ${shown}${actionHint ? ` · ${actionHint}` : ''}`}
                  >
                    {body}
                  </button>
                ) : (
                  <div className="bar" title={`${b.label}: ${shown}`}>
                    {body}
                  </div>
                )}
              </li>
            )
          })}
        </ul>
      )}
    </figure>
  )
}
