import type { Firm } from '../api/types'

/** Firm name and FRN. Actions (View on FCA Register) are in the top bar. */
export function FirmHeader({ firm }: { firm: Firm }) {
  return (
    <header className="firm-header">
      <h1>{firm.name ?? 'Unnamed firm'}</h1>
      <span className="mono muted">FRN {firm.frn}</span>
    </header>
  )
}
