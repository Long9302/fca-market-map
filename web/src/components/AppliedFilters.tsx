import { useFilterOptions } from '../api/hooks'
import { DEFAULT_FILTERS, type Filters, LIST_KEYS, type ListKey, SIZE_KEYS, type SizeKey, activeFilterCount } from '../filters'
import { networkLabel, networkOptions } from '../facets/networks'
import { serviceLabel } from '../text'

interface Props {
  q: string
  filters: Filters
  onChange: (filters: Filters) => void
}

const TITLES: Record<ListKey, string> = {
  network: 'Network',
  region: 'Region',
  type: 'Type',
  status: 'Status',
  service: 'Service',
}

const SIZE_TITLES: Record<SizeKey, (v: string) => string> = {
  advisers: (v) => `Advisers (FCA): ${v.replace('-', '–')}`,
  headcount: (v) => `Headcount (seed estimate): ${v.replace('-', '–')}`,
  focus: (v) => (v === 'pure' ? 'Pure advice' : 'Mixed advice'),
}

interface Chip {
  key: string
  text: string
  remove: () => Filters
}

/** Applied filters as removable chips, plus "Clear all". */
export function AppliedFilters({ q, filters, onChange }: Props) {
  const options = useFilterOptions(q, filters)
  if (activeFilterCount(filters) === 0) return null

  const nets = options.data ? networkOptions(options.data.network, filters.network) : []
  const chips: Chip[] = []
  for (const key of LIST_KEYS) {
    for (const v of filters[key]) {
      const shown = key === 'network' ? networkLabel(nets, v) : key === 'service' ? serviceLabel(v) : v
      chips.push({
        key: `${key}=${v}`,
        text: `${TITLES[key]}: ${shown}`,
        remove: () => ({ ...filters, [key]: filters[key].filter((x) => x !== v) }),
      })
    }
  }
  for (const key of SIZE_KEYS) {
    for (const v of filters[key]) {
      chips.push({
        key: `${key}=${v}`,
        text: SIZE_TITLES[key](v),
        remove: () => ({ ...filters, [key]: filters[key].filter((x) => x !== v) }),
      })
    }
  }
  if (filters.prospects) {
    chips.push({
      key: 'prospects',
      text: `Best prospects (by ${filters.prospects === 'advisers' ? 'advisers' : 'headcount, seed estimate'})`,
      remove: () => ({ ...filters, prospects: null }),
    })
  }
  if (!filters.active_only) {
    chips.push({ key: 'active_only', text: 'Including closed firms', remove: () => ({ ...filters, active_only: true }) })
  }
  if (filters.has_location !== null) {
    chips.push({
      key: 'has_location',
      text: filters.has_location ? 'Has location' : 'Not on map',
      remove: () => ({ ...filters, has_location: null }),
    })
  }

  return (
    <div className="applied" role="region" aria-label="Applied filters">
      <ul className="applied-list">
        {chips.map((c) => (
          <li key={c.key}>
            <button type="button" className="achip" onClick={() => onChange(c.remove())} aria-label={`Remove filter ${c.text}`}>
              <span>{c.text}</span>
              <span aria-hidden="true" className="achip-x">×</span>
            </button>
          </li>
        ))}
      </ul>
      <button type="button" className="link-button" onClick={() => onChange(DEFAULT_FILTERS)}>
        Clear all
      </button>
    </div>
  )
}
