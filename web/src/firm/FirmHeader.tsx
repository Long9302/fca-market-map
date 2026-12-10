import type { Firm, ObsidianMeta } from '../api/types'
import { Link } from '../components/Link'
import { ObsidianStaleNote, firmObsidianText } from '../obsidian'
import { StatusDot } from '../components/StatusDot'
import { firmPath } from '../router'
import { SizeValue, sizeOf } from '../size'
import { longDate } from '../text'
import { summary } from './brief'

const TONE = { active: 'ok', unknown: 'warn' } as const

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

/** Name; a one-line summary from the facts; status (or network) with town
 *  and region; FRN. */
export function FirmHeader({ firm, obsidian }: { firm: Firm; obsidian?: ObsidianMeta }) {
  const customer = firmObsidianText(firm.obsidian)
  const town = firm.contacts.find((c) => c.town?.trim())?.town
  const place = [town, firm.region].filter(Boolean).join(', ')
  const line = summary(firm)
  const others = (firm.trading_names ?? []).map((t) => t.name)
  const facts = [
    firm.companies_house_number?.trim() ? `Companies House ${firm.companies_house_number.trim()}` : null,
    firm.authorised_since ? `Authorised since ${longDate(firm.authorised_since)}` : null,
  ].filter(Boolean)
  const size = sizeOf(firm.size, firm.advisers?.count ?? firm.client_facing_count)
  return (
    <header className="sheet-header">
      <h1>{firm.name ?? 'Unnamed firm'}</h1>
      {line && <p className="brief-summary">{line}</p>}
      {others.length > 0 && (
        <p className="muted small sheet-names">
          Also trades as {others.join(' · ')}
        </p>
      )}
      <p className="sheet-size" aria-label="Size">
        <SizeValue size={size} inline />
      </p>
      <p className="sheet-summary">
        <StatusLine firm={firm} />
        {place && <span className="muted"> · {place}</span>}
      </p>
      {customer && (
        <div className="sheet-obsidian">
          <p className={`obsidian-status obsidian-${(firm.obsidian?.status ?? '').toLowerCase()}`}>{customer}</p>
          {firm.obsidian?.status !== 'UNKNOWN' && <ObsidianStaleNote obsidian={obsidian} small />}
        </div>
      )}
      <p className="muted small sheet-frn">
        <span className="mono muted small">FRN {firm.frn}</span>
        {facts.map((f) => (
          <span key={f}> · {f}</span>
        ))}
      </p>
    </header>
  )
}
