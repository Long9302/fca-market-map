import type { Firm } from '../api/types'
import { Link } from '../components/Link'
import { Dot, StatusDot } from '../components/StatusDot'
import { firmPath } from '../router'
import { fmt } from '../text'
import { Section } from './Section'

/** For network firms: their members. */
export function MembersSection({ members }: { members: NonNullable<Firm['members']> }) {
  return (
    <Section title={`Members (${fmt(members.count)})`}>
      {members.count === 0 ? (
        <p className="muted">No members linked to this network in the seed.</p>
      ) : (
        <ul className="sheet-members">
          {members.list.map((m) => (
            <li key={m.frn}>
              <Link href={firmPath(m.frn)}>{m.name ?? `FRN ${m.frn}`}</Link>
              <span className="mono muted small">{m.frn}</span>
              {m.active_state !== 'active' && <StatusDot label={null} state={m.active_state} />}
              {m.link_source !== 'seed_frn' && (
                <span className="small">
                  <Dot tone="warn">{m.link_label}</Dot>
                </span>
              )}
            </li>
          ))}
        </ul>
      )}
      {(members.out_of_scope ?? 0) > 0 && (
        <p className="muted small">
          Not listed: {fmt(members.out_of_scope!)} {members.out_of_scope === 1 ? 'member' : 'members'} without advisory,
          retirement and investment services.
        </p>
      )}
    </Section>
  )
}
