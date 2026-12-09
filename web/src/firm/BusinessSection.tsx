import type { Firm } from '../api/types'
import { Link } from '../components/Link'
import { Dot } from '../components/StatusDot'
import { firmPath } from '../router'
import { fmt, serviceLabel } from '../text'
import { NotCollected, Row, Rows, Section, Known } from './Section'

const members = (n: number) => `${fmt(n)} ${n === 1 ? 'member' : 'members'}`

/** The firm's network (with its member count), or that it is one. */
export function NetworkValue({ firm }: { firm: Firm }) {
  const n = firm.network
  const seedName =
    firm.seed_network_name && firm.seed_network_name !== n?.name ? (
      <span className="muted small sheet-sub">Name in the seed: “{firm.seed_network_name}”</span>
    ) : null
  if (firm.is_network && n === null) {
    const count = firm.members?.count
    return <span>Is a network{count === undefined ? '' : ` · ${members(count)} in the seed`}</span>
  }
  if (n === null) {
    return (
      <span>
        <span className="muted">None recorded</span>
        {seedName}
      </span>
    )
  }
  const count = typeof n.member_count === 'number' ? n.member_count : null
  return (
    <span>
      {n.frn ? <Link href={firmPath(n.frn)}>{n.name ?? `FRN ${n.frn}`}</Link> : <span>{n.name ?? 'Unknown'}</span>}
      {count !== null && <span className="muted"> · {members(count)}</span>}
      <span className="small sheet-sub">{n.confirmed ? <span className="muted">{n.label}</span> : <Dot tone="warn">{n.label}</Dot>}</span>
      {seedName}
    </span>
  )
}

export function BusinessSection({ firm }: { firm: Firm }) {
  return (
    <Section title="Business">
      <Rows>
        <Row label="Type"><Known>{firm.type}</Known></Row>
        <Row label="Network">
          <NetworkValue firm={firm} />
        </Row>
        <Row label="Services"><Known>{firm.services.map(serviceLabel).join(' · ')}</Known></Row>
        <Row label="Client-facing count">
          {firm.client_facing_count === null ? <NotCollected /> : fmt(firm.client_facing_count)}
        </Row>
        <Row label="People and roles">
          <NotCollected />
        </Row>
        <Row label="Permissions">
          <NotCollected />
        </Row>
      </Rows>
    </Section>
  )
}
