import type { ReactNode } from 'react'

export interface Series {
  key: string
  label: string
  /** A CSS colour (usually a var). */
  color: string
}

/** Swatch + label for each series, with optional text after (counts, %).
 *  Always shown for two or more series, so colour is never the only cue. */
export function Legend({ items, label = 'Key' }: { items: (Series & { text?: ReactNode })[]; label?: string }) {
  return (
    <ul className="legend" aria-label={label}>
      {items.map((s) => (
        <li key={s.key}>
          <span className="legend-swatch" style={{ background: s.color }} aria-hidden="true" />
          <span>{s.label}</span>
          {s.text !== undefined && <span className="legend-text">{s.text}</span>}
        </li>
      ))}
    </ul>
  )
}
