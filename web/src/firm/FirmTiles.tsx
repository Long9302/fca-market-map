import type { Firm } from '../api/types'
import { Link } from '../components/Link'
import { StatTiles, type Tile } from '../components/StatTiles'
import { Dot, StatusDot } from '../components/StatusDot'
import { firmPath } from '../router'
import { fmt } from '../text'

/** Status, Type, Region, Network, Client-facing count and Headcount. */
export function FirmTiles({ firm }: { firm: Firm }) {
  const seed = firm.seed_estimates
  const tiles: Tile[] = [
    { label: 'Status', value: <StatusDot label={firm.status_label} state={firm.active_state} /> },
    { label: 'Type', value: firm.type ?? '—' },
    {
      label: 'Region',
      value: firm.region ?? '—',
      note: firm.has_location ? undefined : 'Not on map',
    },
    networkTile(firm),
    {
      label: 'Client-facing count',
      value: firm.client_facing_count === null ? '—' : fmt(firm.client_facing_count),
      note: firm.client_facing_count === null ? 'awaiting FCA Register' : undefined,
    },
    {
      label: 'Headcount (estimate)',
      value: seed?.employee_count_estimate ?? '—',
      note: 'Seed estimate, not a client-facing count',
    },
  ]
  return <StatTiles tiles={tiles} label="Key facts" />
}

function networkTile(firm: Firm): Tile {
  const n = firm.network
  const seedName =
    firm.seed_network_name && firm.seed_network_name !== n?.name ? (
      <span className="tile-subnote">Name in the seed: “{firm.seed_network_name}”</span>
    ) : null
  if (firm.is_network && n === null) {
    const members = firm.members?.count
    return {
      label: 'Network',
      value: 'Is a network',
      note: members === undefined ? undefined : `${fmt(members)} ${members === 1 ? 'member' : 'members'} in the seed`,
    }
  }
  if (n === null) return { label: 'Network', value: '—', note: seedName ?? 'No network recorded' }
  return {
    label: 'Network',
    value: n.frn ? <Link href={firmPath(n.frn)}>{n.name ?? `FRN ${n.frn}`}</Link> : (n.name ?? '—'),
    note: (
      <>
        {n.confirmed ? n.label : <Dot tone="warn">{n.label}</Dot>}
        {seedName}
      </>
    ),
  }
}
