import { SizeCell, sizeOf } from '../size'
import { type ReactNode, useEffect } from 'react'
import { useCheckins, useMeta, useOverview, useProspects } from '../api/hooks'
import { CheckIns } from '../checkins/CheckIns'
import type { BestProspects, FirmSize, ObsidianMeta, ObsidianOverview, OverviewResponse } from '../api/types'
import { ExportButton } from '../components/ExportButton'
import { Pager } from '../components/Pager'
import { Link } from '../components/Link'
import { StatTiles } from '../components/StatTiles'
import { type Filters, bandValue, listSearch } from '../filters'
import { TAB_PATHS, firmPath, navigate, useLocation } from '../router'
import { fmt, longDate, titleCase } from '../text'
import { Bars } from './Bars'
import { NetworkChanges } from './NetworkChanges'
import { type ProspectsTab, prospectsPageOf, prospectsTabOf, prospectsTypeOf, withProspectsPage, withProspectsTab, withProspectsType } from './prospectsPage'
import { ObsidianSource, ObsidianStaleNote, UNKNOWN_WARNING, obsidianKnown } from '../obsidian'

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
      <Prospects lists={{ true: prospects, winback: o.win_back, expand: o.expand }} filters={filters} obsidian={meta.data?.obsidian} />
      <NetworkChanges changes={o.network_changes} filters={filters} />

      {o.obsidian?.available && (
        <>
          {head('Obsidian customers', <ObsidianSource obsidian={meta.data?.obsidian} prefix="Source: " />)}
          <ObsidianSection ob={o.obsidian} obsidian={meta.data?.obsidian} {...shared} />
        </>
      )}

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

const TABS: { kind: ProspectsTab; label: string; title: string }[] = [
  { kind: 'true', label: 'Best prospects', title: 'Best prospects' },
  { kind: 'winback', label: 'Win back', title: 'Win back' },
  { kind: 'expand', label: 'Expand', title: 'Expand' },
  { kind: 'checkins', label: 'Check-ins', title: 'Check-ins' },
]

/** Who to call, 20 per page: best prospects, and once the Obsidian list is
 *  loaded two more tabs, Win back (former customers) and Expand (customers
 *  with more advisers on the register than on Obsidian, biggest gap first).
 *  The tab and page are in the URL (`prospects_tab`, `prospects_page`);
 *  page 1 comes with the overview, later ones from /api/prospects. */
function Prospects({
  lists,
  filters,
  obsidian,
}: {
  lists: Record<Exclude<ProspectsTab, 'checkins'>, BestProspects | undefined>
  filters: Filters
  obsidian?: ObsidianMeta
}) {
  const { pathname, search } = useLocation()
  const tabs = obsidianKnown(obsidian) && lists.winback && lists.expand ? TABS : TABS.slice(0, 1)
  const wanted = prospectsTabOf(search)
  const tab: ProspectsTab = tabs.some((t) => t.kind === wanted) ? wanted : 'true'
  // Check-ins have their own list (customers due an anniversary call).
  const checkins = useCheckins(filters, tabs.length > 1)
  const kind = tab === 'checkins' ? 'true' : tab
  const first = (lists[kind] ?? lists.true)!
  const page = prospectsPageOf(search)
  // All / DA / AR (best prospects only).
  const only = kind === 'true' ? prospectsTypeOf(search) : null
  const paged = useProspects(filters, page, kind, only)
  // Until the page arrives: the overview's first page (or the last one shown).
  const bp = paged.data && (paged.data.kind ?? 'true') === kind && (paged.data.prospect_type ?? null) === only ? paged.data : first
  const byType = (paged.data?.kind ?? 'true') === 'true' ? (paged.data?.by_type ?? lists.true?.by_type) : lists.true?.by_type
  const pageSize = bp.page_size ?? 20
  const pageCount = bp.page_count ?? Math.ceil(bp.count / pageSize)
  const shownPage = bp.page ?? 1
  const goTo = (p: number) => navigate(pathname + withProspectsPage(search, p), { replace: true })
  // A page past the end (an old link, fewer prospects now): the last page.
  useEffect(() => {
    if (paged.data && !paged.isPlaceholderData && pageCount > 0 && page > pageCount) goTo(pageCount)
  })
  const callList: Filters = {
    ...filters,
    prospects: kind === 'true' ? true : kind,
    ...(only ? { type: [only === 'da' ? 'Directly authorised' : 'Appointed Representative'] } : {}),
  }
  const listHref = TAB_PATHS.list + listSearch('', callList)
  const title = TABS.find((t) => t.kind === kind)!.title
  const what = kind === 'true' ? 'to call' : kind === 'winback' ? 'to win back' : 'to expand'
  const tabBar = tabs.length > 1 && (
    <div className="prospect-tabs" role="tablist" aria-label="Who to call">
      {tabs.map((t) => (
        <button
          key={t.kind}
          type="button"
          role="tab"
          aria-selected={t.kind === tab}
          className={t.kind === tab ? 'prospect-tab on' : 'prospect-tab'}
          onClick={() => navigate(pathname + withProspectsTab(search, t.kind), { replace: true })}
        >
          {t.label}{' '}
          <span className="facet-count">{fmt((t.kind === 'checkins' ? checkins.data?.count : lists[t.kind]?.count) ?? 0)}</span>
        </button>
      ))}
    </div>
  )
  if (tab === 'checkins') {
    return (
      <section className="panel prospects" aria-labelledby="prospects-title">
        {tabBar}
        {checkins.data ? (
          <div className={checkins.isPlaceholderData ? 'stale' : undefined}>
            <CheckIns data={checkins.data} obsidian={obsidian} />
          </div>
        ) : checkins.isError ? (
          <p className="error">Couldn't load check-ins: {checkins.error.message}</p>
        ) : (
          <p className="muted small">Loading check-ins…</p>
        )}
      </section>
    )
  }
  return (
    <section className="panel prospects" aria-labelledby="prospects-title">
      {tabBar}
      <div className="prospects-head">
        <div>
          <h3 id="prospects-title" className="panel-title">
            {title}
          </h3>
          <p className="prospects-count">
            <span className="tile-value">{fmt(bp.count)}</span> {bp.count === 1 ? 'firm' : 'firms'} {what}
          </p>
          {(kind !== 'true' || bp.customers_excluded) && <ObsidianSource obsidian={obsidian} prefix="Obsidian status: " />}
        </div>
        <ExportButton
          filters={callList}
          label="Export call list"
          fileName={kind === 'true' ? 'call-list' : `call-list-${kind}`}
          title={`Exactly these firms (${title.toLowerCase()}, with the current filters), as CSV.`}
        />
      </div>
      {kind === 'true' && obsidian?.state === 'unknown' && (
        <p className="obsidian-warning" role="alert">
          {UNKNOWN_WARNING}
        </p>
      )}
      <ObsidianStaleNote obsidian={obsidian} small />
      {kind === 'true' && byType && (
        <div className="prospect-types" role="radiogroup" aria-label="Firm type">
          {(
            [
              [null, 'All', byType.da + byType.ar],
              ['da', 'DA', byType.da],
              ['ar', 'AR', byType.ar],
            ] as const
          ).map(([t, label, n]) => (
            <button
              key={label}
              type="button"
              role="radio"
              aria-checked={only === t}
              className={only === t ? 'prospect-type on' : 'prospect-type'}
              title={t === 'da' ? 'Directly authorised' : t === 'ar' ? 'Appointed representatives' : 'Both'}
              onClick={() => navigate(pathname + withProspectsType(search, t), { replace: true })}
            >
              {label} <span className="facet-count">{fmt(n)}</span>
            </button>
          ))}
        </div>
      )}
      <ul className="prospect-rules" aria-label="Rules">
        {bp.rules.map((r) => (
          <li key={r}>{r}</li>
        ))}
      </ul>
      {bp.count === 0 ? (
        <p className="muted small">
          {bp.rules.length === 1 ? 'No firms meet the rule' : `No firms meet all ${bp.rules.length} rules`} with these filters.
        </p>
      ) : (
        <div className={paged.isPlaceholderData ? 'table-scroll stale' : 'table-scroll'}>
          <div className="prospects-tools">
            <span className="muted small">
              {kind === 'expand'
                ? 'Biggest gap first (register advisers minus active on Obsidian)'
                : bp.by_advisers
                  ? 'Largest first (advisers)'
                  : 'By name'}
            </span>
            <Link href={listHref} className="prospects-all">
              View all in list
            </Link>
            <Pager page={shownPage} pageCount={pageCount} pageSize={pageSize} total={bp.count} onPage={goTo} what="prospects" />
          </div>
          <table className="prospect-table" aria-label={title}>
            <thead>
              <tr>
                <th scope="col">Firm</th>
                {kind === 'true' && (
                  <>
                    <th scope="col" title="DA: directly authorised. AR: appointed representative.">
                      Type
                    </th>
                    <th scope="col">Network</th>
                  </>
                )}
                <th scope="col">Location</th>
                {bp.by_advisers && kind !== 'expand' && (
                  <th scope="col" className="num">
                    Size
                  </th>
                )}
                {kind === 'expand' && (
                  <>
                    <th scope="col" className="num">
                      Advisers (FCA)
                    </th>
                    <th scope="col" className="num">
                      On Obsidian
                    </th>
                    <th scope="col" className="num">
                      Gap
                    </th>
                  </>
                )}
                {kind === 'winback' && <th scope="col">Signed up</th>}
                <th scope="col">Phone</th>
              </tr>
            </thead>
            <tbody>
              {bp.top.map((p) => (
                <tr key={p.frn}>
                  <td>
                    <Link href={firmPath(p.frn)}>{p.name ?? `FRN ${p.frn}`}</Link>
                  </td>
                  {kind === 'true' && (
                    <>
                      <td>{p.type ?? ''}</td>
                      <td>{p.network ? <Link href={firmPath(p.network.frn)}>{p.network.name ?? `FRN ${p.network.frn}`}</Link> : null}</td>
                    </>
                  )}
                  <td>{[p.town && titleCase(p.town), p.region].filter(Boolean).join(', ') || <span className="muted">Not known</span>}</td>
                  {bp.by_advisers && kind !== 'expand' && (
                    <td className="num col-size">
                      <SizeCell size={sizeOf(p.size, p.advisers)} />
                    </td>
                  )}
                  {kind === 'expand' && (
                    <>
                      <td className="num">{p.advisers == null ? '' : fmt(p.advisers)}</td>
                      <td className="num">{p.obsidian_advisers == null ? '' : fmt(p.obsidian_advisers)}</td>
                      <td className="num">{p.gap == null ? '' : fmt(p.gap)}</td>
                    </>
                  )}
                  {kind === 'winback' && <td>{p.first_signed_up ? longDate(p.first_signed_up) : ''}</td>}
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

/** Obsidian customers in the selection: firms by status (click to filter),
 *  and coverage by region and by network, largest white space (firms that
 *  aren't customers) first; clicking applies that region or network. */
function ObsidianSection({ ob, obsidian, filters, onFilters }: FilterProps & { ob: ObsidianOverview; obsidian?: ObsidianMeta }) {
  const source = <ObsidianSource obsidian={obsidian} prefix="" />
  const coverage = (customers: number, firms: number, share: number) => `${fmt(customers)} of ${fmt(firms)} · ${pct(share)}`
  const selectedOne = (list: string[] | undefined, v: string) => list?.length === 1 && list[0] === v
  return (
    <>
      <ObsidianStaleNote obsidian={obsidian} small />
      <div className="overview-charts">
        <Bars
          title="Firms by Obsidian status"
          subtitle={<>{`${coverage(ob.customers, ob.firms, ob.share)} customers`} · {source}</>}
          actionHint="Show only firms with this status"
          bars={ob.by_status
            .filter((s) => s.value !== 'unknown')
            .map((s) => ({
              key: s.value,
              label: s.label,
              value: s.count,
              valueText: plural(s.count, 'firm'),
              selected: selectedOne(filters.obsidian, s.value),
              onSelect: () => onFilters({ ...filters, obsidian: [s.value] }),
            }))}
        />
        <Bars
          title="Coverage by region"
          subtitle={<>Customers / firms · most firms not yet customers first · {source}</>}
          actionHint="Show only this region"
          max={1}
          bars={ob.coverage_by_region.map((r) => ({
            key: r.region ?? 'none',
            label: r.region ?? 'No region',
            value: r.share,
            valueText: coverage(r.customers, r.firms, r.share),
            selected: r.region != null && selectedOne(filters.region, r.region),
            onSelect: r.region == null ? undefined : () => onFilters({ ...filters, region: [r.region!] }),
          }))}
        />
        <Bars
          title="Coverage by network (top 10 by white space)"
          subtitle={<>Member firms that are customers · {source}</>}
          actionHint="Show only this network's members"
          empty="No network members for these filters."
          max={1}
          bars={ob.coverage_by_network.map((n) => ({
            key: n.network_frn,
            label: n.name ?? `FRN ${n.network_frn}`,
            value: n.share,
            valueText: coverage(n.customers, n.firms, n.share),
            selected: selectedOne(filters.network, n.network_frn),
            onSelect: () => onFilters({ ...filters, network: [n.network_frn] }),
          }))}
        />
      </div>
      {ob.unmatched > 0 && (
        <p className="muted small obsidian-unmatched">
          {plural(ob.unmatched, 'onboarded FRN')} not found in the FCA data, so not on the map ({source}).
        </p>
      )}
    </>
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
