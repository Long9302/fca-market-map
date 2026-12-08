import type { RefObject } from 'react'
import { useSearch } from '../api/hooks'
import { AppliedFilters } from '../components/AppliedFilters'
import { ComingSoon } from '../components/ComingSoon'
import { FilterPanel } from '../components/FilterPanel'
import { ResultsList } from '../components/ResultsList'
import type { ListNav } from '../components/SearchBox'
import { Tabs } from '../components/Tabs'
import { type Filters, activeFilterCount, toParams } from '../filters'
import type { Tab } from '../router'

interface Props {
  tab: Tab
  q: string
  filters: Filters
  search: string
  onFilters: (f: Filters) => void
  nav: RefObject<ListNav | null>
}

export function ListPage({ tab, q, filters, search, onFilters, nav }: Props) {
  return (
    <div className="workspace">
      <FilterPanel q={q} filters={filters} onChange={onFilters} />
      <main className="main">
        <Tabs current={tab} search={search} />
        <AppliedFilters q={q} filters={filters} onChange={onFilters} />
        {tab === 'list' && <ListTab q={q} filters={filters} onFilters={onFilters} nav={nav} />}
        {tab === 'map' && (
          <ComingSoon title="Map">
            Firms with a location, clustered on a CARTO Dark Matter base map. Uses the same filters. Coming in the next step.
          </ComingSoon>
        )}
        {tab === 'overview' && (
          <ComingSoon title="Overview">
            Counts by region, type, status and network for the current filters, and CSV export. Coming in the next step.
          </ComingSoon>
        )}
      </main>
    </div>
  )
}

function ListTab({ q, filters, onFilters, nav }: Omit<Props, 'tab' | 'search'>) {
  const search = useSearch(q, filters)
  const filtered = activeFilterCount(filters) > 0

  if (search.isPending) return <p className="state">Searching…</p>
  if (search.isError) return <p className="state error">Search failed: {search.error.message}</p>

  const { total, results } = search.data
  return (
    <section className={search.isPlaceholderData ? 'list stale' : 'list'} aria-busy={search.isFetching}>
      <p className="count" aria-live="polite">
        <strong>{total.toLocaleString('en-GB')}</strong> {total === 1 ? 'firm' : 'firms'}
        {q ? <> matching “{q}”</> : filtered ? ' matching the filters' : ''}
        {total > results.length && <span className="muted"> · showing the first {results.length}</span>}
      </p>
      {!q && total > 0 && (
        <p className="muted small hint">
          Type a firm name, FRN, postcode or town to search. ↑/↓ to move, Enter to open.
        </p>
      )}
      {total === 0 ? (
        <div className="empty">
          <p>{q ? <>No firms match “{q}”{filtered && ' with these filters'}.</> : 'No firms match these filters.'}</p>
          {filtered && (
            <p className="muted small">
              Try removing a filter, or{' '}
              <button
                type="button"
                className="link-button"
                onClick={() => onFilters({ ...filters, network: [], region: [], type: [], status: [], service: [], active_only: false, has_location: null })}
              >
                search all firms
              </button>
              .
            </p>
          )}
        </div>
      ) : (
        // Keyed by query: new results start with nothing selected.
        <ResultsList key={toParams(q, filters).toString()} data={search.data} nav={nav} />
      )}
    </section>
  )
}
