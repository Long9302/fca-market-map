import { type ReactNode, useState } from 'react'
import { useMeta, useOverview } from '../api/hooks'
import type { AdvisersVsStaff, FirmSize, OverviewResponse } from '../api/types'
import { ExportButton } from '../components/ExportButton'
import { Link } from '../components/Link'
import { StatTiles } from '../components/StatTiles'
import { type Filters, type Measure, bandValue } from '../filters'
import { firmPath } from '../router'
import { fmt, titleCase } from '../text'
import { type Bar, Bars } from './Bars'
import { approx } from './format'
import { MeasureSwitch } from './MeasureSwitch'
import { MEASURES } from './measures'

interface Props {
  filters: Filters
  onFilters: (f: Filters) => void
}

const pct = (share: number) => `${Math.round(share * 100)}%`
const plural = (n: number, one: string) => `${fmt(n)} ${n === 1 ? one : `${one}s`}`

/** The overview, for sales: who to call, then size, where and networks.
 *  One measure at a time (advisers or headcount), chosen in any section
 *  header; advisers by default once the FCA Register has them. */
export function OverviewTab({ filters, onFilters }: Props) {
  const meta = useMeta()
  const advisersAvailable = (meta.data?.firms_with_advisers_counted ?? 0) > 0
  const [chosen, setChosen] = useState<Measure | null>(null)
  const measure: Measure = advisersAvailable ? (chosen ?? 'advisers') : 'headcount'
  // Wait for /api/meta, so the first request already uses the right measure.
  const overview = useOverview(filters, measure, !meta.isPending)

  if (meta.isPending || overview.isPending) return <p className="panel state">Loading overview…</p>
  if (overview.isError) return <p className="panel state error">Overview failed: {overview.error.message}</p>
  const o = overview.data
  const size = o.firm_size
  // A server from before these charts sends none of their data.
  if (!size) {
    return (
      <section className="overview" aria-label="Overview">
        <Headlines o={o} />
        <p className="panel state">Restart the server (make dev) to see the sales overview.</p>
      </section>
    )
  }

  const head = (title: string, note?: ReactNode) => (
    <div className="overview-section-head">
      <h2 className="overview-section">{title}</h2>
      {note}
      <MeasureSwitch value={measure} onChange={setChosen} advisersAvailable={advisersAvailable} />
    </div>
  )
  const awaiting = !advisersAvailable && <span className="muted small">Advisers: awaiting FCA Register</span>
  const shared = { size, measure, filters, onFilters }

  return (
    <section className={overview.isPlaceholderData ? 'overview stale' : 'overview'} aria-label="Overview">
      <Headlines o={o} />

      {head('Who to call', awaiting)}
      <Prospects {...shared} />

      {head('Firm size', awaiting)}
      <div className="overview-charts">
        <SizeBands {...shared} />
        <AdvisersVsStaffPanel avs={o.advisers_vs_staff} advisersAvailable={advisersAvailable} />
        <PureVsMixed {...shared} />
      </div>

      {head('Where', awaiting)}
      <div className="overview-charts">
        <ByRegion {...shared} />
      </div>

      {head('Networks', awaiting)}
      <div className="overview-charts">
        <ByNetwork {...shared} />
      </div>

      <p className="note">
        Figures from the internal GTM seed (December 2025), IFA-only and skewed towards St. James's Place. Headcount is
        the seed's estimate and may include non-advisers.
      </p>
    </section>
  )
}

interface ChartProps {
  size: FirmSize
  measure: Measure
  filters: Filters
  onFilters: (f: Filters) => void
}

/** "seed estimate" on every headcount chart; the source on adviser ones. */
const caveat = (m: Measure) => MEASURES[m].caveat

/** The measure's total as shown: headcount sums are rounded estimates. */
const total = (m: Measure, n: number) => (m === 'headcount' ? `${approx(n)} staff` : plural(n, 'adviser'))

function Prospects({ size, measure, filters }: ChartProps) {
  const bp = size.best_prospects
  if (!bp) return <p className="panel state">No adviser counts for these filters.</p>
  const unit = measure === 'advisers' ? 'Advisers' : 'Staff (seed estimate)'
  const callList: Filters = { ...filters, prospects: bp.filter.prospects }
  return (
    <section className="panel prospects" aria-labelledby="prospects-title">
      <div className="prospects-head">
        <div>
          <h3 id="prospects-title" className="panel-title">
            Best prospects
          </h3>
          <p className="prospects-count">
            <span className="tile-value">{fmt(bp.count)}</span> {bp.count === 1 ? 'firm' : 'firms'} to call
          </p>
        </div>
        <ExportButton
          filters={callList}
          label="Export call list"
          fileName="call-list"
          title="Exactly these best prospects (with the current filters), as CSV."
        />
      </div>
      <ul className="prospect-rules" aria-label="Rules">
        {bp.rules.map((r) => (
          <li key={r}>{r}</li>
        ))}
      </ul>
      {bp.top.length === 0 ? (
        <p className="muted small">No firms meet all four rules with these filters.</p>
      ) : (
        <div className="table-scroll">
          <table className="prospect-table">
            <caption className="muted small">
              {bp.count > bp.listed ? `Top ${bp.listed} of ${fmt(bp.count)}, largest first` : 'Largest first'}
              {measure === 'headcount' && ' · headcount is a seed estimate'}
            </caption>
            <thead>
              <tr>
                <th scope="col">Firm</th>
                <th scope="col">Location</th>
                <th scope="col" className="num">
                  {unit}
                </th>
                <th scope="col">Phone</th>
              </tr>
            </thead>
            <tbody>
              {bp.top.map((p) => (
                <tr key={p.frn}>
                  <td>
                    <Link href={firmPath(p.frn)}>{p.name ?? `FRN ${p.frn}`}</Link>
                  </td>
                  <td>{[p.town && titleCase(p.town), p.region].filter(Boolean).join(', ') || <span className="muted">Not known</span>}</td>
                  <td className="num">{fmt(p.value)}</td>
                  <td>{p.phone ? <a href={`tel:${p.phone.replace(/\s+/g, '')}`}>{p.phone}</a> : null}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  )
}

function SizeBands({ size, measure, filters, onFilters }: ChartProps) {
  const key = measure // the filter key matches the measure
  const unit = measure === 'advisers' ? 'advisers' : 'staff'
  const selected = filters[key]
  return (
    <Bars
      title={measure === 'advisers' ? 'Adviser size bands' : 'Size bands (headcount, seed estimate)'}
      subtitle={`${caveat(measure)} · firms per band · known for ${fmt(size.known)} firms`}
      actionHint="Show only firms in this band"
      bars={(size.bands ?? []).map((b) => {
        const value = bandValue(b.band)
        return {
          key: b.band,
          label: `${b.band} ${b.band === '1' && unit === 'advisers' ? 'adviser' : unit}`,
          value: b.count,
          valueText: plural(b.count, 'firm'),
          selected: selected.length === 1 && selected[0] === value,
          onSelect: () => onFilters({ ...filters, [key]: [value] }),
        }
      })}
    />
  )
}

/** Mixed firms with many staff but few advisers: the seed's headcount
 *  overstates them as advice firms. Staff and advisers side by side. */
function AdvisersVsStaffPanel({ avs, advisersAvailable }: { avs?: AdvisersVsStaff; advisersAvailable: boolean }) {
  const title = 'Advisers vs staff'
  if (!advisersAvailable || !avs?.available) {
    return (
      <figure className="panel bars">
        <figcaption className="chart-head">
          <span className="chart-titles">
            <span className="panel-title">{title}</span>
            <span className="chart-subtitle">Many staff, few advisers: firms whose headcount overstates their advice team</span>
          </span>
        </figcaption>
        <p className="muted small">Advisers: awaiting FCA Register.</p>
      </figure>
    )
  }
  const rows = [...avs.points]
    .filter((p) => p.staff > 0 && p.advisers / p.staff <= avs.staff_heavy_share)
    .sort((a, b) => a.advisers / a.staff - b.advisers / b.staff || b.staff - a.staff)
    .slice(0, 10)
  return (
    <figure className="panel bars">
      <figcaption className="chart-head">
        <span className="chart-titles">
          <span className="panel-title">{title}</span>
          <span className="chart-subtitle">
            Firms where advisers are {pct(avs.staff_heavy_share)} of staff or fewer ({fmt(avs.staff_heavy)}) · staff: seed
            estimate; advisers: FCA Register
          </span>
        </span>
      </figcaption>
      {rows.length === 0 ? (
        <p className="muted small">None for these filters.</p>
      ) : (
        <table className="avs-table">
          <thead>
            <tr>
              <th scope="col">Firm</th>
              <th scope="col">Staff · advisers</th>
              <th scope="col">Focus</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((p) => (
              <tr key={p.frn} className={p.advice_focus === 'mixed' ? 'avs-mixed' : undefined}>
                <td>
                  <Link href={firmPath(p.frn)}>{p.name ?? `FRN ${p.frn}`}</Link>
                </td>
                <td>
                  {fmt(p.staff)} staff · {plural(p.advisers, 'adviser')}
                </td>
                <td>{p.advice_focus === 'mixed' ? <span className="tag tag-mixed">Mixed</span> : 'Pure'}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </figure>
  )
}

function PureVsMixed({ size, measure, filters, onFilters }: ChartProps) {
  const label = { pure: 'Pure advice', mixed: 'Mixed (also accountancy, legal or software)' }
  return (
    <Bars
      title="Pure vs mixed advice firms"
      subtitle={`Firms by advice focus · ${caveat(measure)}`}
      actionHint="Show only these firms"
      bars={(size.focus ?? [])
        .filter((f) => f.focus !== null)
        .map((f): Bar => {
          const focus = f.focus as 'pure' | 'mixed'
          return {
            key: focus,
            label: label[focus],
            value: f.firms,
            valueText: `${plural(f.firms, 'firm')} · ${total(measure, f.sum)}`,
            selected: filters.focus.length === 1 && filters.focus[0] === focus,
            onSelect: () => onFilters({ ...filters, focus: [focus] }),
          }
        })}
    />
  )
}

function ByRegion({ size, measure, filters, onFilters }: ChartProps) {
  // Bar length: advisers when that measure is on, otherwise firms. The seed's
  // staff estimate is only a secondary label, never the bar.
  const advisers = measure === 'advisers'
  return (
    <Bars
      title={advisers ? 'Advisers by region' : 'Firms by region'}
      subtitle={
        advisers
          ? `${caveat(measure)} · bar: advisers per region`
          : 'Bar: firms per region · staff: seed estimate, may include non-advisers'
      }
      actionHint="Show only this region"
      bars={[...(size.by_region ?? [])]
        // Longest bar first; firms with no region last.
        .sort((a, b) => Number(a.region === null) - Number(b.region === null) || (advisers ? b.sum - a.sum : b.firms - a.firms))
        .map((r) => {
          const region = r.region
          return {
            key: region ?? '(none)',
            label: region ?? 'No region (not placed)',
            value: advisers ? r.sum : r.firms,
            valueText: advisers ? `${plural(r.sum, 'adviser')} · ${plural(r.firms, 'firm')}` : plural(r.firms, 'firm'),
            note: advisers ? undefined : `~${fmt(r.sum)} staff, seed estimate`,
            selected: region !== null && filters.region.length === 1 && filters.region[0] === region,
            onSelect: region === null ? undefined : () => onFilters({ ...filters, region: [region] }),
          }
        })}
    />
  )
}

function ByNetwork({ size, measure, filters, onFilters }: ChartProps) {
  return (
    <Bars
      title={measure === 'advisers' ? 'Advisers by network (top 10)' : 'Headcount by network (top 10, seed estimate)'}
      subtitle={`${caveat(measure)} · sum over member firms`}
      actionHint="Show only this network's members"
      empty="No network members with a value for these filters."
      bars={(size.by_network ?? []).map((n) => ({
        key: n.network_frn,
        label: n.name ?? `FRN ${n.network_frn}`,
        value: n.sum,
        valueText: `${total(measure, n.sum)} · ${plural(n.firms, 'firm')}`,
        selected: filters.network.length === 1 && filters.network[0] === n.network_frn,
        onSelect: () => onFilters({ ...filters, network: [n.network_frn] }),
      }))}
    />
  )
}

function Headlines({ o }: { o: OverviewResponse }) {
  const networks = o.by_type.find((t) => t.type === 'Network')?.count ?? 0
  const active = o.by_active.active + o.by_active.unknown
  const tiles = [
    { label: 'Firms', value: fmt(o.total) },
    {
      label: 'Active',
      value: fmt(active),
      note: o.by_active.unknown ? `incl. ${fmt(o.by_active.unknown)} with unknown status` : undefined,
    },
    { label: 'Closed', value: fmt(o.by_active.closed) },
    { label: 'Networks', value: fmt(networks) },
    {
      label: 'On map',
      value: fmt(o.placement.placed),
      note: o.total ? `${pct(o.placement.placed / o.total)} of firms` : undefined,
    },
  ]
  return <StatTiles tiles={tiles} label="Headline figures" />
}
