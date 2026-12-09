import type { Firm } from '../api/types'
import { Link } from '../components/Link'
import { StatusDot } from '../components/StatusDot'
import { firmPath } from '../router'

const TONE = { active: 'ok', closed: 'off', unknown: 'warn' } as const

/** "Appointed representative of <network>" for an active AR with a known
 *  network; otherwise the status, as dot + text. */
function StatusLine({ firm }: { firm: Firm }) {
  const n = firm.network
  const ofNetwork = firm.active_state === 'active' && firm.type === 'Appointed Representative' && n && (n.frn || n.name)
  if (!ofNetwork) return <StatusDot label={firm.status_label} state={firm.active_state} />
  return (
    <span className="dot-text">
      <span className={`dot dot-${TONE[firm.active_state]}`} aria-hidden="true" />
      <span>
        Appointed representative of{' '}
        {n.frn ? <Link href={firmPath(n.frn)}>{n.name ?? `FRN ${n.frn}`}</Link> : n.name}
        {!n.confirmed && <span className="muted"> (unconfirmed)</span>}
      </span>
    </span>
  )
}

/** Name; status (or network) with town and region; FRN. */
export function FirmHeader({ firm }: { firm: Firm }) {
  const town = firm.contacts.find((c) => c.town?.trim())?.town
  const place = [town, firm.region].filter(Boolean).join(', ')
  return (
    <header className="sheet-header">
      <h1>{firm.name ?? 'Unnamed firm'}</h1>
      <p className="sheet-summary">
        <StatusLine firm={firm} />
        {place && <span className="muted"> · {place}</span>}
      </p>
      <p className="mono muted small sheet-frn">FRN {firm.frn}</p>
    </header>
  )
}
