import { useOverview } from '../api/hooks'
import type { OverviewResponse } from '../api/types'
import type { Filters } from '../filters'
import { type Bar, Bars } from './Bars'

interface Props {
  filters: Filters
  onFilters: (f: Filters) => void
}

const fmt = (n: number) => n.toLocaleString('en-GB')
const pct = (share: number) => `${Math.round(share * 100)}%`

export function OverviewTab({ filters, onFilters }: Props) {
  const overview = useOverview(filters)
  if (overview.isPending) return <p className="state">Loading overview…</p>
  if (overview.isError) return <p className="state error">Overview failed: {overview.error.message}</p>
  const o = overview.data

  return (
    <section className={overview.isPlaceholderData ? 'overview stale' : 'overview'} aria-label="Overview">
      <Headlines o={o} />
      <div className="overview-charts">
        <Bars
          title="Top 10 networks by member count"
          actionHint="Show only this network's members"
          bars={o.top_networks.map((n) => ({
            key: n.network_frn,
            label: n.name ?? `FRN ${n.network_frn}`,
            value: n.members,
            selected: filters.network.length === 1 && filters.network[0] === n.network_frn,
            onSelect: () => onFilters({ ...filters, network: [n.network_frn] }),
          }))}
        />
        <Bars
          title="Firms by region"
          actionHint="Show only this region"
          bars={o.by_region.map((r): Bar => {
            const region = r.region
            return {
              key: region ?? '(none)',
              label: region ?? 'No region (not placed)',
              value: r.count,
              selected: region !== null && filters.region.length === 1 && filters.region[0] === region,
              onSelect: region === null ? undefined : () => onFilters({ ...filters, region: [region] }),
            }
          })}
        />
        <Bars
          title="Contact details filled in"
          max={1}
          bars={(['phone', 'email', 'website', 'postcode'] as const).map((k) => ({
            key: k,
            label: k[0].toUpperCase() + k.slice(1),
            value: o.contact_fill[k].share,
            valueText: `${pct(o.contact_fill[k].share)} (${fmt(o.contact_fill[k].filled)})`,
          }))}
        />
      </div>
      <p className="note">
        Figures from the internal GTM seed (December 2025), IFA-only and skewed towards St. James's Place.
      </p>
    </section>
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
      label: 'Placed on map',
      value: fmt(o.placement.placed),
      note: o.total ? `${pct(o.placement.placed / o.total)} of firms` : undefined,
    },
  ]
  return (
    <dl className="tiles">
      {tiles.map((t) => (
        <div key={t.label} className="tile">
          <dt>{t.label}</dt>
          <dd className="tile-value">{t.value}</dd>
          {t.note && <dd className="tile-note">{t.note}</dd>}
        </div>
      ))}
    </dl>
  )
}
