import type { Firm } from '../api/types'
import { StatusBadge } from '../components/Badges'
import { registerSearchUrl } from './register'

export function FirmHeader({ firm }: { firm: Firm }) {
  return (
    <header className="firm-header">
      <h1>{firm.name ?? 'Unnamed firm'}</h1>
      <div className="firm-header-meta">
        <span className="mono">FRN {firm.frn}</span>
        <StatusBadge label={firm.status_label} state={firm.active_state} />
        {firm.type && firm.type !== firm.status_label && <span className="badge badge-type">{firm.type}</span>}
        <a href={registerSearchUrl(firm.frn)} target="_blank" rel="noopener noreferrer" className="external">
          View on FCA Register ↗
        </a>
      </div>
    </header>
  )
}
