import { SizeValue, sizeOf } from '../size'
import { type ReactNode, useEffect } from 'react'
import { useMeta, useOverview, useProspects } from '../api/hooks'
import type { BestProspects, FirmSize, ObsidianMeta, OverviewResponse } from '../api/types'
import { ExportButton } from '../components/ExportButton'
import { Pager } from '../components/Pager'
import { Link } from '../components/Link'
import { StatTiles } from '../components/StatTiles'
import { type Filters, bandValue, listSearch } from '../filters'
import { TAB_PATHS, firmPath, navigate, useLocation } from '../router'
import { fmt, titleCase } from '../text'
import { Bars } from './Bars'
import { NetworkChanges } from './NetworkChanges'
import { prospectsPageOf, withProspectsPage } from './prospectsPage'
import { ObsidianStaleNote, UNKNOWN_WARNING } from '../obsidian'

interface Props {
  filters: Filters
  onFilters: (f: Filters) => void
}

const pct = (share: number) => `${Math.round(share * 100)}%`
const plural = (n: number, one: string) => `${fmt(n)} ${n === 1 ? one : `${one}s`}`

/** Where adviser figures come from, on every adviser chart. */
const ADVISERS_SOURCE = 'Advisers: client-facing people on the FCA Register'

export const NO_ADVISERS_YET = 'Firm size by advisers will appear once FCA Register data is available.'

/** The overview, for sales: who to call, then size (advisers only, once
 *  the FCA Register has them), where and networks. The seed's headcount
 *  and year founded are unreliable and never shown. */
export function OverviewTab({ filters, onFilters }: Props) {
  const meta = useMeta()
  const overview = useOverview(filters)

  if (meta.isPending || overview.isPending) return <p className="panel state">Loading overview…</p>
  if (overview.isError) return <p className="panel state error">Overview failed: {overview.error.message}</p>
  const o = overview.data
  const size = o.firm_size
  const prospects = o.best_prospects
  // A server from before these charts sends none of their data.
  if (!size || !prospects) {
    return (
      <section className="overview" aria-label="Overview">
        <Headlines o={o} />
        <p className="panel state">Restart the server (make dev) to see the sales overview.</p>
      </section>
    )
  }
  // Adviser data anywhere in the database (these filters may hold none).
  const advisersAvailable = (meta.data?.firms_with_advisers_counted ?? 0) > 0 || size.available
  const head = (title: string, note?: ReactNode) => (
    <div className="overview-section-head">
      <h2 className="overview-section">{title}</h2>
      {note}
    </div>
  )
  const shared = { filters, onFilters }

  return (
    <section className={overview.isPlaceholderData ? 'overview stale' : 'overview'} aria-label="Overview">
      <ObsidianStaleNote obsidian={meta.data?.obsidian} />
      <Headlines o={o} />

      {head('Who to call')}
      <Prospects bp={prospects} filters={filters} obsidian={meta.data?.obsidian} />
      <NetworkChanges changes={o.network_changes} filters={filters} />

      {head('Firm size')}
      {!advisersAvailable ? (
        <p className="panel state">{NO_ADVISERS_YET}</p>
      ) : !size.available ? (
        <p className="panel state">No adviser counts for these filters.</p>
      ) : (
        <div className="overview-charts">
          <SizeBands size={size} {...shared} />
          <AdvisersByNetwork size={size} {...shared} />
        </div>
      )}

      {head('Where')}
      <div className="overview-charts">
        <ByRegion o={o} size={size} {...shared} />
      </div>

      {head('Networks')}
      <div className="overview-charts">
        <ByNetwork o={o} {...shared} />
      </div>

      <p className="note">
        Figures from the internal GTM seed (December 2025), IFA-only and skewed towards St. James's Place. Adviser
        counts come only from the FCA Register.
      </p>
    </section>
  )
}

interface FilterProps {
  filters: Filters
  onFilters: (f: Filters) => void
}

/** Best prospects, 20 per page. The page is in the URL (`prospects_page`);
 *  page 1 comes with the overview, later ones from /api/prospects. */
function Prospects({ bp: first, filters, obsidian }: { bp: BestProspects; filters: Filters; obsidian?: ObsidianMeta }) {
  const { pathname, search } = useLocation()
  const page = prospectsPageOf(search)
  const paged = useProspects(filters, page)
  // Until the page arrives: the overview's first page (or the last one shown).
  const bp = paged.data ?? first
  const pageSize = bp.page_size ?? 20
  const pageCount = bp.page_count ?? Math.ceil(bp.count / pageSize)
  const shownPage = bp.page ?? 1
  const goTo = (p: number) => navigate(pathname + withProspectsPage(search, p), { replace: true })
  // A page past the end (an old link, fewer prospects now): the last page.
  useEffect(() => {
    if (paged.data && !paged.isPlaceholderData && pageCount > 0 && page > pageCount) goTo(pageCount)
  })
  const callList: Filters = { ...filters, prospects: true }
  const listHref = TAB_PATHS.list + listSearch('', callList)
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
      {obsidian?.state === 'unknown' && (
        <p className="obsidian-warning" role="alert">
          {UNKNOWN_WARNING}
        </p>
      )}
      <ObsidianStaleNote obsidian={obsidian} small />
      <ul className="prospect-rules" aria-label="Rules">
        {bp.rules.map((r) => (
          <li key={r}>{r}</li>
        ))}
      </ul>
      {bp.count === 0 ? (
        <p className="muted small">No firms meet all {bp.rules.length} rules with these filters.</p>
      ) : (
        <div className={paged.isPlaceholderData ? 'table-scroll stale' : 'table-scroll'}>
          <div className="prospects-tools">
            <span className="muted small">{bp.by_advisers ? 'Largest first (advisers; networks by member firms)' : 'By name'}</span>
            <Link href={listHref} className="prospects-all">
              View all in list
            </Link>
            <Pager page={shownPage} pageCount={pageCount} pageSize={pageSize} total={bp.count} onPage={goTo} what="prospects" />
          </div>
          <table className="prospect-table" aria-label="Best prospects">
            <thead>
              <tr>
                <th scope="col">Firm</th>
                <th scope="col">Location</th>
                {bp.by_advisers && (
                  <th scope="col" className="num">
                    Size
                  </th>
                )}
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
                  {bp.by_advisers && (
                    <td className="num">
                      <SizeValue size={sizeOf(p.size, p.advisers)} inline />
                    </td>
                  )}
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

function SizeBands({ size, filters, onFilters }: FilterProps & { size: FirmSize }) {
  const selected = filters.advisers
  return (
    <Bars
      title="Adviser size bands"
      subtitle={`${ADVISERS_SOURCE} · firms per band · known for ${fmt(size.known)} firms`}
      actionHint="Show only firms in this band"
      bars={(size.bands ?? []).map((b) => {
        const value = bandValue(b.band)
        return {
          key: b.band,
          label: `${b.band} ${b.band === '1' ? 'adviser' : 'advisers'}`,
          value: b.count,
          valueText: plural(b.count, 'firm'),
          selected: selected.length === 1 && selected[0] === value,
          onSelect: () => onFilters({ ...filters, advisers: [value] }),
        }
      })}
    />
  )
}

function AdvisersByNetwork({ size, filters, onFilters }: FilterProps & { size: FirmSize }) {
  return (
    <Bars
      title="Advisers by network (top 10)"
      subtitle={`${ADVISERS_SOURCE} · sum over member firms`}
      actionHint="Show only this network's members"
      empty="No network members with adviser counts for these filters."
      bars={(size.by_network ?? []).map((n) => ({
        key: n.network_frn,
        label: n.name ?? `FRN ${n.network_frn}`,
        value: n.sum,
        valueText: `${plural(n.sum, 'adviser')} · ${plural(n.firms, 'firm')}`,
        selected: filters.network.length === 1 && filters.network[0] === n.network_frn,
        onSelect: () => onFilters({ ...filters, network: [n.network_frn] }),
      }))}
    />
  )
}

/** Firms per region (bar length); advisers as a second label once counted. */
function ByRegion({ o, size, filters, onFilters }: FilterProps & { o: OverviewResponse; size: FirmSize }) {
  const advisers = new Map((size.available ? (size.by_region ?? []) : []).map((r) => [r.region, r.sum]))
  return (
    <Bars
      title="Firms by region"
      subtitle={size.available ? `Bar: firms per region · ${ADVISERS_SOURCE}` : 'Bar: firms per region'}
      actionHint="Show only this region"
      bars={[...o.by_region]
        // Longest bar first; firms with no region last.
        .sort((a, b) => Number(a.region === null) - Number(b.region === null) || b.count - a.count)
        .map((r) => {
          const region = r.region
          const n = advisers.get(region)
          return {
            key: region ?? '(none)',
            label: region ?? 'No region (not placed)',
            value: r.count,
            valueText: plural(r.count, 'firm'),
            note: n === undefined ? undefined : plural(n, 'adviser'),
            selected: region !== null && filters.region.length === 1 && filters.region[0] === region,
            onSelect: region === null ? undefined : () => onFilters({ ...filters, region: [region] }),
          }
        })}
    />
  )
}

/** Member firms per network (top 10). */
function ByNetwork({ o, filters, onFilters }: FilterProps & { o: OverviewResponse }) {
  return (
    <Bars
      title="Member firms by network (top 10)"
      subtitle="Firms linked to each network"
      actionHint="Show only this network's members"
      empty="No network members for these filters."
      bars={o.top_networks.map((n) => ({
        key: n.network_frn,
        label: n.name ?? `FRN ${n.network_frn}`,
        value: n.members,
        valueText: plural(n.members, 'firm'),
        selected: filters.network.length === 1 && filters.network[0] === n.network_frn,
        onSelect: () => onFilters({ ...filters, network: [n.network_frn] }),
      }))}
    />
  )
}

function Headlines({ o }: { o: OverviewResponse }) {
  const ofType = (type: string) => o.by_type.find((t) => t.type === type)?.count ?? 0
  const tiles = [
    { label: 'Firms', value: fmt(o.total) },
    { label: 'Directly authorised', value: fmt(ofType('Directly authorised')) },
    { label: 'Appointed representatives', value: fmt(ofType('Appointed Representative')) },
    { label: 'Networks', value: fmt(ofType('Network')) },
    {
      label: 'On map',
      value: fmt(o.placement.placed),
      note: o.total ? `${pct(o.placement.placed / o.total)} of firms` : undefined,
    },
  ]
  return <StatTiles tiles={tiles} label="Headline figures" />
}
