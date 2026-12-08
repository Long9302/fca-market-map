import type { Firm } from '../api/types'
import { ActiveBadge } from '../components/Badges'
import { Link } from '../components/Link'
import { firmPath } from '../router'
import { Row, Section } from './Section'

/** The network this firm belongs to, labelled exactly as the API gives it. */
export function NetworkSection({ firm }: { firm: Firm }) {
  const n = firm.network
  const seedNameDiffers = firm.seed_network_name && firm.seed_network_name !== n?.name
  return (
    <Section title="Network">
      {n === null ? (
        <p className="muted">No network recorded.</p>
      ) : (
        <dl className="facts">
          {n.frn ? (
            <Row label="Network">
              <Link href={firmPath(n.frn)}>{n.name ?? `FRN ${n.frn}`}</Link>{' '}
              <span className="mono muted">FRN {n.frn}</span>
            </Row>
          ) : null}
          <Row label="Link">
            <span className={n.confirmed ? '' : 'badge badge-warn'}>{n.label}</span>
          </Row>
        </dl>
      )}
      {seedNameDiffers && (
        <p className="muted small">Network name in the seed: “{firm.seed_network_name}”</p>
      )}
    </Section>
  )
}

/** For network firms: their members. */
export function MembersSection({ members }: { members: NonNullable<Firm['members']> }) {
  return (
    <Section title={`Members (${members.count.toLocaleString('en-GB')})`} className="card-wide">
      {members.count === 0 ? (
        <p className="muted">No members linked to this network in the seed.</p>
      ) : (
        <ul className="members">
          {members.list.map((m) => (
            <li key={m.frn}>
              <Link href={firmPath(m.frn)}>{m.name ?? `FRN ${m.frn}`}</Link>
              <ActiveBadge state={m.active_state} />
              <span className="mono muted small">{m.frn}</span>
              {m.link_source !== 'seed_frn' && <span className="badge badge-warn">{m.link_label}</span>}
            </li>
          ))}
        </ul>
      )}
    </Section>
  )
}
