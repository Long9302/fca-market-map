import type { Firm } from '../api/types'
import { Link } from '../components/Link'
import { Dot } from '../components/StatusDot'
import { firmPath, personPath } from '../router'
import { longDate } from '../text'
import { Section } from './Section'

/** People listed for the firm on the FCA Register, linked to their pages;
 *  hidden without register data. */
export function PeopleSection({ firm }: { firm: Firm }) {
  const list = firm.people?.list
  if (!list?.length) return null
  return (
    <Section title={`People (${list.length})`}>
      <ul className="people-list" aria-label="People">
        {list.map((p) => (
          <li key={p.irn}>
            <Link href={personPath(p.irn)}>{p.name ?? p.irn}</Link>
            {p.name && <span className="mono muted small"> {p.irn}</span>}
            {p.status && <span className="muted small"> · {p.status}</span>}
            {p.customer_facing && <span className="muted small"> · customer-facing</span>}
          </li>
        ))}
      </ul>
    </Section>
  )
}

const span = (from: string | null, to: string | null) =>
  [from ? `from ${longDate(from)}` : null, to ? `to ${longDate(to)}` : 'to now'].filter(Boolean).join(' ')

/** The firm's networks from the AR lists, with dates (current first);
 *  hidden without them (the seed version). */
export function NetworkHistorySection({ firm }: { firm: Firm }) {
  const rows = firm.network_history
  if (!rows?.length) return null
  return (
    <Section title="Network history">
      <ul className="network-history" aria-label="Network history">
        {rows.map((h, i) => (
          <li key={i}>
            {h.loaded ? <Link href={firmPath(h.network_frn)}>{h.network_name}</Link> : <span>{h.network_name}</span>}
            <span className="muted small"> · {h.current ? 'current' : 'previous'} · {span(h.effective_from, h.effective_to)}</span>
          </li>
        ))}
      </ul>
      <p className="muted small">Dates from the network's appointed representatives list (FCA Register).</p>
    </Section>
  )
}

/** A flag when the FCA Register lists disciplinary history; nothing when
 *  it lists none (or it wasn't collected). */
export function DisciplinarySection({ firm }: { firm: Firm }) {
  const records = firm.disciplinary
  if (!records?.length) return null
  return (
    <Section title="Disciplinary history">
      <p>
        <Dot tone="warn">
          {records.length} {records.length === 1 ? 'record' : 'records'} on the FCA Register
        </Dot>
      </p>
    </Section>
  )
}
