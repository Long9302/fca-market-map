import type { NetworkChangeBlock, NetworkChanges as Changes } from '../api/types'
import { Link } from '../components/Link'
import { type Filters, NETWORK_CHANGES, listSearch } from '../filters'
import { TAB_PATHS, firmPath } from '../router'
import { fmt, longDate } from '../text'

/** Recent network changes from the FCA AR lists: joined in the last 6
 *  months, left in the last 12. Each count is what the list shows with the
 *  same filters plus that change. Hidden without AR lists (the seed). */
export function NetworkChanges({ changes, filters }: { changes: Changes | undefined; filters: Filters }) {
  if (!changes?.available || !changes.joined || !changes.left) return null
  return (
    <section className="panel network-changes" aria-label="Network changes">
      <h3 className="panel-title">Network changes</h3>
      <div className="change-blocks">
        <Block id="joined" b={changes.joined} verb="joined" filters={filters} />
        <Block id="left" b={changes.left} verb="left" filters={filters} />
      </div>
      <p className="muted small">
        Dates from each network’s appointed representatives list (FCA Register). “Last N months” runs back from the
        latest such date in the data.
      </p>
    </section>
  )
}

function Block({ id, b, verb, filters }: { id: string; b: NetworkChangeBlock; verb: string; filters: Filters }) {
  const value = b.filter.network_change
  const href = TAB_PATHS.list + listSearch('', { ...filters, network_change: [value] })
  const titleId = `change-${id}`
  return (
    <div className="change-block" role="group" aria-labelledby={titleId}>
      <p id={titleId}>
        <span className="tile-value">{fmt(b.count)}</span> {b.count === 1 ? 'firm' : 'firms'} {verb} a network in the
        last {b.months} months
      </p>
      {b.until && (
        <p className="muted small">
          {b.since ? longDate(b.since) : '…'} to {longDate(b.until)}
        </p>
      )}
      {b.examples.length > 0 && (
        <ul className="change-examples" aria-label={`Examples: ${NETWORK_CHANGES[value] ?? value}`}>
          {b.examples.map((e) => (
            <li key={`${e.frn}-${e.network_frn}`}>
              <Link href={firmPath(e.frn)}>{e.name ?? `FRN ${e.frn}`}</Link>
              <span className="muted small">
                {' '}
                · {e.network_name} · {e.date ? longDate(e.date) : 'no date'}
              </span>
            </li>
          ))}
        </ul>
      )}
      {b.count > 0 && <Link href={href}>View all in list</Link>}
      {b.not_loaded > 0 && (
        <p className="muted small">
          Also {fmt(b.not_loaded)} on the AR lists outside the map’s scope (not in the data), not counted.
        </p>
      )}
    </div>
  )
}
