import { useNearby } from '../api/hooks'
import type { Firm, NearbyFirm } from '../api/types'
import { Link } from '../components/Link'
import { firmPath } from '../router'
import { titleCase } from '../text'
import { milesText } from './brief'
import { Section } from './Section'

/** Up to 5 firms within 10 miles, nearest first, and for an appointed
 *  representative up to 5 members of its network nearby. Not shown for a
 *  firm without a location. */
export function NearbySection({ firm }: { firm: Firm }) {
  const placed = firm.has_location && firm.latitude !== null && firm.longitude !== null
  const q = useNearby(firm.frn, placed)
  if (!placed) return null
  const radius = q.data?.radius_miles ?? 10
  return (
    <Section title="Nearby">
      {q.isPending && <p className="muted small">Finding firms nearby…</p>}
      {q.isError && <p className="error small">Nearby firms unavailable: {q.error.message}</p>}
      {q.data && (
        <>
          <NearbyList label={`Firms within ${radius} miles`} firms={q.data.nearby} empty={`No other firms within ${radius} miles.`} />
          {q.data.network && (
            <NearbyList
              label={`${q.data.network.name ?? 'Network'} members nearby`}
              firms={q.data.network.members}
              empty={`No other ${q.data.network.name ?? 'network'} members within ${radius} miles.`}
            />
          )}
        </>
      )}
    </Section>
  )
}

function NearbyList({ label, firms, empty }: { label: string; firms: NearbyFirm[]; empty: string }) {
  return (
    <div className="nearby-group">
      <h3 className="nearby-title small">{label}</h3>
      {firms.length === 0 ? (
        <p className="muted small">{empty}</p>
      ) : (
        <ol className="nearby-list" aria-label={label}>
          {firms.map((f) => (
            <li key={f.frn}>
              <Link href={firmPath(f.frn)}>{f.name ?? `FRN ${f.frn}`}</Link>
              {f.town && <span className="muted small"> · {titleCase(f.town)}</span>}
              <span className="nearby-distance muted small">{milesText(f.distance_miles)}</span>
            </li>
          ))}
        </ol>
      )}
    </div>
  )
}
