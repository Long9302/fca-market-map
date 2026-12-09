import { useOverview } from '../api/hooks'
import type { OverviewResponse } from '../api/types'
import { StatTiles } from '../components/StatTiles'
import type { Filters } from '../filters'
import { fmt } from '../text'
import { type Bar, Bars } from './Bars'
import { Columns } from './Columns'
import { decades } from './format'
import { Pareto } from './Pareto'
import { SizeCharts } from './SizeCharts'
import { StackedRows } from './StackedRows'
import { StructureBar } from './StructureBar'
import { TYPE_SERIES } from './palette'

interface Props {
  filters: Filters
  onFilters: (f: Filters) => void
}

const pct = (share: number) => `${Math.round(share * 100)}%`

export function OverviewTab({ filters, onFilters }: Props) {
  const overview = useOverview(filters)
  if (overview.isPending) return <p className="panel state">Loading overview…</p>
  if (overview.isError) return <p className="panel state error">Overview failed: {overview.error.message}</p>
  const o = overview.data
  // A server from before these charts sends none of their data.
  const charts = o.size !== undefined

  return (
    <section className={overview.isPlaceholderData ? 'overview stale' : 'overview'} aria-label="Overview">
      <Headlines o={o} />
      {!charts && <p className="panel state">Restart the server (make dev) to see the market and size charts.</p>}
      <h2 className="overview-section">Market</h2>
      <div className="overview-charts">
        {charts && (
          <>
            <StructureBar byType={o.by_type} total={o.total} />
            <Pareto
              title="Network concentration"
              subtitle={`Top 10 networks by appointed representatives · ${fmt(o.network_concentration.linked_ars)} ARs linked to a network`}
              unit="ARs"
              actionHint="Show only this network's members"
              items={o.network_concentration.top.map((n) => ({
                key: n.network_frn,
                label: n.name ?? `FRN ${n.network_frn}`,
                value: n.ars,
                cumulative: n.cumulative_share,
                selected: filters.network.length === 1 && filters.network[0] === n.network_frn,
                onSelect: () => onFilters({ ...filters, network: [n.network_frn] }),
              }))}
            />
            <StackedRows
              title="Region by type"
              subtitle="Directly authorised and appointed representatives per region, largest first (networks not shown)"
              series={TYPE_SERIES.slice(0, 2)}
              actionHint="Show only this region"
              rows={o.region_by_type
                .filter((r) => r.da + r.ar > 0)
                .map((r) => {
                  const region = r.region
                  return {
                    key: region ?? '(none)',
                    label: region ?? 'No region (not placed)',
                    values: [r.da, r.ar],
                    selected: region !== null && filters.region.length === 1 && filters.region[0] === region,
                    onSelect: region === null ? undefined : () => onFilters({ ...filters, region: [region] }),
                  }
                })}
            />
            <Columns
              title="Firm age"
              subtitle={`Firms by decade founded (seed) · Year founded known for ${fmt(o.founded.known)} of ${fmt(o.total)} firms`}
              unit="firms"
              columns={decades(o.founded.by_decade)}
            />
          </>
        )}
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
          title="Contact fields filled in"
          max={1}
          bars={(['phone', 'email', 'website', 'postcode'] as const).map((k) => ({
            key: k,
            label: k[0].toUpperCase() + k.slice(1),
            value: o.contact_fill[k].share,
            valueText: `${pct(o.contact_fill[k].share)} (${fmt(o.contact_fill[k].filled)})`,
          }))}
        />
      </div>
      {charts && (
        <>
          <h2 className="overview-section">Firm size</h2>
          <div className="overview-charts">
            <SizeCharts o={o} filters={filters} onFilters={onFilters} />
          </div>
        </>
      )}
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
      label: 'On map',
      value: fmt(o.placement.placed),
      note: o.total ? `${pct(o.placement.placed / o.total)} of firms` : undefined,
    },
  ]
  return <StatTiles tiles={tiles} label="Headline figures" />
}
