import { type RefObject, Suspense, lazy, useEffect, useRef } from 'react'
import { useSearch } from '../api/hooks'
import { AppliedFilters } from '../components/AppliedFilters'
import { ExportButton } from '../components/ExportButton'
import { Pager } from '../components/Pager'
import { FilterPanel } from '../components/FilterPanel'
import { ResultsList } from '../components/ResultsList'
import type { ListNav } from '../components/SearchBox'
import { Tabs } from '../components/Tabs'
import { OverviewTab } from '../overview/OverviewTab'
import { type Filters, activeFilterCount, listSearch, toParams } from '../filters'
import type { Tab } from '../router'

interface Props {
  tab: Tab
  q: string
  filters: Filters
  /** 1-based list page, from the URL. */
  page: number
  search: string
  onFilters: (f: Filters) => void
  onPage: (page: number, opts?: { replace?: boolean }) => void
  nav: RefObject<ListNav | null>
}

// The map (maplibre) loads only when its tab is first opened.
const MapTab = lazy(() => import('../map/MapTab'))

export function ListPage({ tab, q, filters, page, search, onFilters, onPage, nav }: Props) {
  return (
    <div className="workspace">
      <FilterPanel q={q} filters={filters} onChange={onFilters} />
      <main className="main">
        <div className="tabs-row">
          <Tabs current={tab} search={search} />
          <ExportButton filters={filters} />
        </div>
        <AppliedFilters q={q} filters={filters} onChange={onFilters} />
        {tab !== 'list' && q && (
          <p className="muted small q-note">
            The search “{q}” applies to the List only; the {tab} uses the filters.
          </p>
        )}
        {tab === 'list' && <ListTab q={q} filters={filters} page={page} onFilters={onFilters} onPage={onPage} nav={nav} />}
        {tab === 'map' && (
          <Suspense fallback={<p className="state">Loading map…</p>}>
            <MapTab filters={filters} />
          </Suspense>
        )}
        {tab === 'overview' && <OverviewTab filters={filters} onFilters={onFilters} />}
      </main>
    </div>
  )
}

function ListTab({ q, filters, page, onFilters, onPage, nav }: Omit<Props, 'tab' | 'search'>) {
  const search = useSearch(q, filters, page)
  const filtered = activeFilterCount(filters) > 0
  const top = useRef<HTMLElement>(null)
  const pageCount = search.data?.page_count ?? 0

  // A page past the end (old link, results shrank): go to the last page.
  useEffect(() => {
    if (!search.isPlaceholderData && pageCount > 0 && page > pageCount) onPage(pageCount, { replace: true })
  }, [page, pageCount, search.isPlaceholderData, onPage])

  const goTo = (p: number) => {
    const target = Math.min(Math.max(1, p), Math.max(1, pageCount))
    if (target === page) return
    onPage(target)
    top.current?.scrollIntoView({ block: 'start' })
  }

  if (search.isPending) return <p className="state">Searching…</p>
  if (search.isError) return <p className="state error">Search failed: {search.error.message}</p>

  const { total } = search.data
  const pager = (
    <Pager page={search.data.page} pageCount={pageCount} pageSize={search.data.page_size} total={total} onPage={goTo} />
  )
  return (
    <section ref={top} className={search.isPlaceholderData ? 'list stale' : 'list'} aria-busy={search.isFetching}>
      <div className="list-head">
        <p className="count">
          <strong>{total.toLocaleString('en-GB')}</strong> {total === 1 ? 'firm' : 'firms'}
          {q ? <> matching “{q}”</> : filtered ? ' matching the filters' : ''}
        </p>
        {total > 0 && pager}
      </div>
      {!q && total > 0 && (
        <p className="muted small hint">
          Type a firm name, FRN, postcode or town to search. ↑/↓ to move, Enter to open, PageUp/PageDown to change page.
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
        <>
          {/* Keyed by query and page: new results start with nothing selected. */}
          <ResultsList
            key={`${toParams(q, filters)}#${search.data.page}`}
            data={search.data}
            nav={nav}
            search={listSearch(q, filters)}
            onPageStep={(d) => goTo(page + d)}
          />
          {pageCount > 1 && <div className="list-foot">{pager}</div>}
        </>
      )}
    </section>
  )
}
