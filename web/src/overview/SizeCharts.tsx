import { useId, useState } from 'react'
import type { OverviewResponse, SizeMeasure } from '../api/types'
import type { Filters } from '../filters'
import { fmt } from '../text'
import { Bars } from './Bars'
import { approx } from './format'
import { StackedRows } from './StackedRows'
import { bandColor, bandLabel } from './palette'

export type Measure = 'headcount' | 'client_facing'

/** What each measure is, said in every chart that uses it. Headcount is the
 *  seed's estimate and never a client-facing count. */
const MEASURE: Record<Measure, { name: string; subtitle: string; unit: string }> = {
  headcount: { name: 'Headcount (seed estimate)', subtitle: 'Headcount: seed estimate, not client-facing', unit: 'staff' },
  client_facing: { name: 'Client-facing (FCA)', subtitle: 'Client-facing count from the FCA Register', unit: 'client-facing staff' },
}

/** Pick a measure for one chart. Client-facing stays disabled, with a note,
 *  until any firm has an FCA client-facing count. */
export function MeasureSwitch({ value, onChange, clientFacing }: { value: Measure; onChange: (m: Measure) => void; clientFacing: boolean }) {
  const name = useId()
  return (
    <div className="measure-switch" role="radiogroup" aria-label="Measure">
      {(['headcount', 'client_facing'] as const).map((m) => {
        const disabled = m === 'client_facing' && !clientFacing
        return (
          <label key={m} className={disabled ? 'seg seg-disabled' : value === m ? 'seg seg-on' : 'seg'} title={disabled ? 'Awaiting FCA Register' : undefined}>
            <input type="radio" name={name} checked={value === m} disabled={disabled} onChange={() => onChange(m)} />
            {MEASURE[m].name}
            {disabled && <span className="seg-note"> · awaiting FCA Register</span>}
          </label>
        )
      })}
    </div>
  )
}

/** A chart's measure: its own choice, falling back to headcount whenever
 *  client-facing data is missing. */
function useMeasure(clientFacing: boolean): [Measure, (m: Measure) => void] {
  const [m, setM] = useState<Measure>('headcount')
  return [clientFacing ? m : 'headcount', setM]
}

const coverage = (s: SizeMeasure, total: number) => `known for ${fmt(s.known)} of ${fmt(total)} firms`


const plural = (n: number, one: string) => `${fmt(n)} ${n === 1 ? one : `${one}s`}`

interface Props {
  o: OverviewResponse
  filters: Filters
  onFilters: (f: Filters) => void
}

/** Charts 5–9: firm size, each with its own measure switch; one measure per chart. */
export function SizeCharts({ o, filters, onFilters }: Props) {
  return (
    <>
      <SizeBands o={o} />
      <StaffByRegion o={o} filters={filters} onFilters={onFilters} />
      <StaffByNetwork o={o} filters={filters} onFilters={onFilters} />
      <AverageByType o={o} />
      <BandsByRegion o={o} filters={filters} onFilters={onFilters} />
    </>
  )
}

function useChart(o: OverviewResponse) {
  const [measure, setMeasure] = useMeasure(o.size.client_facing_available)
  const data = o.size[measure]
  const info = MEASURE[measure]
  const controls = <MeasureSwitch value={measure} onChange={setMeasure} clientFacing={o.size.client_facing_available} />
  return { data, info, controls }
}

function SizeBands({ o }: { o: OverviewResponse }) {
  const { data, info, controls } = useChart(o)
  return (
    <Bars
      title="Firm size bands"
      subtitle={`${info.subtitle} · firms per band · ${coverage(data, o.total)}`}
      controls={controls}
      bars={data.bands
        .filter((b) => b.band !== '0' || b.count > 0)
        .map((b) => ({ key: b.band, label: bandLabel(b.band, info.unit), value: b.count, valueText: plural(b.count, 'firm') }))}
    />
  )
}

function StaffByRegion({ o, filters, onFilters }: Props) {
  const { data, info, controls } = useChart(o)
  return (
    <Bars
      title="Estimated staff by region"
      subtitle={`${info.subtitle} · sum, rounded to the nearest 10 · ${coverage(data, o.total)}`}
      controls={controls}
      actionHint="Show only this region"
      bars={data.by_region.map((r) => {
        const region = r.region
        return {
          key: region ?? '(none)',
          label: region ?? 'No region (not placed)',
          value: r.sum,
          valueText: `${approx(r.sum)} · ${plural(r.firms, 'firm')}`,
          selected: region !== null && filters.region.length === 1 && filters.region[0] === region,
          onSelect: region === null ? undefined : () => onFilters({ ...filters, region: [region] }),
        }
      })}
    />
  )
}

function StaffByNetwork({ o, filters, onFilters }: Props) {
  const { data, info, controls } = useChart(o)
  return (
    <Bars
      title="Estimated staff by network (top 10)"
      subtitle={`${info.subtitle} · sum over member firms, rounded to the nearest 10`}
      controls={controls}
      actionHint="Show only this network's members"
      empty="No network members with a value for these filters."
      bars={data.by_network.map((n) => ({
        key: n.network_frn,
        label: n.name ?? `FRN ${n.network_frn}`,
        value: n.sum,
        valueText: `${approx(n.sum)} · ${plural(n.firms, 'firm')}`,
        selected: filters.network.length === 1 && filters.network[0] === n.network_frn,
        onSelect: () => onFilters({ ...filters, network: [n.network_frn] }),
      }))}
    />
  )
}

const TYPE_ORDER = ['Directly authorised', 'Appointed Representative', 'Network']

function AverageByType({ o }: { o: OverviewResponse }) {
  const { data, info, controls } = useChart(o)
  const rows = TYPE_ORDER.map((t) => data.by_type.find((r) => r.type === t)).filter((r) => r !== undefined)
  return (
    <Bars
      title="Average firm size by type"
      subtitle={`${info.subtitle} · mean ${info.unit} per firm with a value`}
      controls={controls}
      bars={rows
        .filter((r) => r.average !== null)
        .map((r) => ({
          key: r.type ?? '',
          label: r.type === 'Appointed Representative' ? 'Appointed representative' : (r.type ?? 'Not known'),
          value: r.average!,
          valueText: `${r.average!.toLocaleString('en-GB', { maximumFractionDigits: 1 })} (${fmt(r.known)} of ${plural(r.firms, 'firm')})`,
        }))}
      empty="No firms with a value for these filters."
    />
  )
}

function BandsByRegion({ o, filters, onFilters }: Props) {
  const { data, info, controls } = useChart(o)
  const series = o.size.bands.map((b) => ({ key: b, label: bandLabel(b, info.unit), color: bandColor(b) }))
  return (
    <StackedRows
      title="Size bands by region"
      subtitle={`${info.subtitle} · firms per band · ${coverage(data, o.total)}`}
      controls={controls}
      series={series}
      actionHint="Show only this region"
      rows={data.bands_by_region.map((r) => {
        const region = r.region
        return {
          key: region ?? '(none)',
          label: region ?? 'No region (not placed)',
          values: r.counts,
          valueText: fmt(r.total),
          selected: region !== null && filters.region.length === 1 && filters.region[0] === region,
          onSelect: region === null ? undefined : () => onFilters({ ...filters, region: [region] }),
        }
      })}
    />
  )
}
