import type { ReactNode } from 'react'

export interface Tile {
  label: string
  value: ReactNode
  /** Small muted text under the value. */
  note?: ReactNode
}

/** A row of dashboard stat tiles. */
export function StatTiles({ tiles, label }: { tiles: Tile[]; label: string }) {
  return (
    <dl className="tiles" aria-label={label}>
      {tiles.map((t) => (
        <div key={t.label} className="tile">
          <dt className="tile-label">{t.label}</dt>
          <dd className="tile-value">{t.value}</dd>
          {t.note && <dd className="tile-note">{t.note}</dd>}
        </div>
      ))}
    </dl>
  )
}
