import { useFilterOptions } from '../api/hooks'
import { BUSINESS_LABELS, NETWORK_CHANGES, OBSIDIAN_LABELS, PROSPECT_LABELS, DEFAULT_FILTERS, type Filters, LIST_KEYS, type ListKey, SIZE_KEYS, type SizeKey, activeFilterCount } from '../filters'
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
  service: 'Service',
  business: 'Business',
}

const SIZE_TITLES: Record<SizeKey, (v: string) => string> = {
  advisers: (v) => `Advisers (FCA): ${v.replace('-', '–')}`,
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
      const shown =
        key === 'network' ? networkLabel(nets, v) : key === 'service' ? serviceLabel(v) : key === 'business' ? BUSINESS_LABELS[v] ?? v : v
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
      text: PROSPECT_LABELS[String(filters.prospects)] ?? 'Best prospects',
      remove: () => ({ ...filters, prospects: false }),
    })
  }
  for (const v of filters.obsidian ?? []) {
    chips.push({
      key: `obsidian=${v}`,
      text: `Obsidian: ${OBSIDIAN_LABELS[v] ?? v}`,
      remove: () => ({ ...filters, obsidian: (filters.obsidian ?? []).filter((x) => x !== v) }),
    })
  }
  if (filters.near) {
    const near = filters.near
    chips.push({
      key: `near=${near}`,
      text: `Within 10 miles of FRN ${near}`,
      remove: () => {
        const rest = { ...filters }
        delete rest.near
        return rest
      },
    })
  }
  if (filters.event) {
    const event = filters.event
    chips.push({
      key: `event=${event}`,
      text: `Within 20 miles of event ${event}`,
      remove: () => {
        const rest = { ...filters }
        delete rest.event
        return rest
      },
    })
  }
  for (const v of filters.network_change ?? []) {
    chips.push({
      key: `network_change=${v}`,
      text: NETWORK_CHANGES[v] ?? v,
      remove: () => ({ ...filters, network_change: (filters.network_change ?? []).filter((x) => x !== v) }),
    })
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
