import { useFilterOptions, useMeta } from '../api/hooks'
import { OBSIDIAN_LABELS, type Filters, type ListKey } from '../filters'
import { ObsidianSource, obsidianKnown } from '../obsidian'
import { CheckFacet } from '../facets/CheckFacet'
import { ChipFacet } from '../facets/ChipFacet'
import { NetworkFacet } from '../facets/NetworkFacet'
import { networkOptions } from '../facets/networks'
import { Toggle } from '../facets/Toggle'
import { TypeSegments } from '../facets/TypeSegments'

interface Props {
  q: string
  filters: Filters
  onChange: (filters: Filters) => void
}

const plain = (values: string[]) => values.map((v) => ({ value: v, label: v }))

/** The faceted sidebar. Every count reflects the other filters (and the
 *  search text), as returned by /api/filters. */
export function FilterPanel({ q, filters, onChange }: Props) {
  const options = useFilterOptions(q, filters)
  const obsidian = useMeta().data?.obsidian
  const set = (key: ListKey) => (values: string[]) => onChange({ ...filters, [key]: values })
  const data = options.data
  const counts = data?.counts

  return (
    <aside className="filters" aria-label="Filters" aria-busy={options.isFetching}>
      <h2 className="visually-hidden">Filters</h2>
      <div className="facet">
        <Toggle
          label="Has location"
          hint="Placed on the map"
          checked={filters.has_location === true}
          onChange={(on) => onChange({ ...filters, has_location: on ? true : null })}
        />
      </div>

      {options.isPending && <p className="muted facet">Loading filters…</p>}
      {options.isError && <p className="error facet">Filters unavailable: {options.error.message}</p>}
      {data && (
        <>
          <TypeSegments options={data.type} counts={counts?.type} selected={filters.type} onChange={set('type')} />
          <CheckFacet
            title="Business"
            options={data.business ?? []}
            counts={counts?.business}
            selected={filters.business}
            onChange={set('business')}
          />
          {obsidianKnown(obsidian) && (
            <div className="facet-obsidian">
              <CheckFacet
                title="Obsidian"
                options={Object.entries(OBSIDIAN_LABELS).map(([value, label]) => ({ value, label }))}
                counts={counts?.obsidian}
                selected={filters.obsidian ?? []}
                onChange={(values) => onChange({ ...filters, obsidian: values })}
              />
              <ObsidianSource obsidian={obsidian} prefix="" />
            </div>
          )}
          <CheckFacet title="Status" options={plain(data.status)} counts={counts?.status} selected={filters.status} onChange={set('status')} />
          <CheckFacet title="Region" options={plain(data.region)} counts={counts?.region} selected={filters.region} onChange={set('region')} top={6} />
          <ChipFacet title="Service" options={data.service} counts={counts?.service} selected={filters.service} onChange={set('service')} />
          <NetworkFacet
            options={networkOptions(data.network, filters.network)}
            counts={counts?.network}
            selected={filters.network}
            onChange={set('network')}
          />
        </>
      )}
    </aside>
  )
}
