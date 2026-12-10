import { type RefObject, Suspense, lazy, useEffect, useRef, useState } from 'react'
import { useMeta, useSearch } from '../api/hooks'
import { AppliedFilters } from '../components/AppliedFilters'
import { ColumnsMenu } from '../components/ColumnsMenu'
import { SortMenu } from '../components/SortMenu'
import {
  type ColumnId,
  type Density,
  columnsParam,
  effectiveColumns,
  parseColumns,
  saveColumns,
  saveDensity,
  storedDensity,
} from '../components/columns'
import { Pager } from '../components/Pager'
import { FilterPanel } from '../components/FilterPanel'
import { PeopleResults } from '../components/PeopleResults'
import { ResultsList } from '../components/ResultsList'
import type { ListNav } from '../components/SearchBox'
import { OverviewTab } from '../overview/OverviewTab'
import { type Filters, type ListView, activeFilterCount, listSearch, toParams } from '../filters'
import type { Tab } from '../router'

interface Props {
  tab: Tab
  q: string
  filters: Filters
  /** 1-based list page, from the URL. */
  page: number
  onFilters: (f: Filters) => void
  onPage: (page: number, opts?: { replace?: boolean }) => void
  /** Sort and columns, from the URL. */
  view: ListView
  /** Change the view: a new sort starts at page 1 (a history entry); a
   *  column change keeps the page and replaces the URL. */
  onView: (view: ListView, opts: { firstPage: boolean }) => void
  nav: RefObject<ListNav | null>
}

// The map (maplibre) loads only when its tab is first opened.
const MapTab = lazy(() => import('../map/MapTab'))

export function ListPage({ tab, q, filters, page, onFilters, onPage, view, onView, nav }: Props) {
  return (
    <div className="workspace">
      <FilterPanel q={q} filters={filters} onChange={onFilters} />
      <main className="main">
        <h1 className="visually-hidden">{tab === 'list' ? 'Search firms' : tab === 'map' ? 'Map of firms' : 'Overview'}</h1>
        <AppliedFilters q={q} filters={filters} onChange={onFilters} />
        {tab !== 'list' && q && (
          <p className="muted small q-note">
            The search “{q}” applies to Search only; the {tab} uses the filters.
          </p>
        )}
        {tab === 'list' && (
          <ListTab q={q} filters={filters} page={page} onFilters={onFilters} onPage={onPage} view={view} onView={onView} nav={nav} />
        )}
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

function ListTab({ q, filters, page, onFilters, onPage, view, onView, nav }: Omit<Props, 'tab'>) {
  const search = useSearch(q, filters, page, true, view.sort)
  const meta = useMeta()
  const hasAdvisers = (meta.data?.firms_with_advisers_counted ?? 0) > 0
  const columns = effectiveColumns(view.cols, hasAdvisers)
  const [density, setDensity] = useState<Density>(storedDensity)

  // Remembered columns not yet in the URL: put them there, so the address
  // always shows (and shares) the columns on screen.
  // Only once /api/meta says whether there is adviser data (that changes
  // the default and which columns are offered).
  const urlCols = parseColumns(view.cols)
  const wantParam = columnsParam(columns, hasAdvisers)
  const metaKnown = meta.data !== undefined
  useEffect(() => {
    if (metaKnown && urlCols === null && wantParam !== null) onView({ ...view, cols: wantParam }, { firstPage: false })
  }, [metaKnown, urlCols, wantParam, view, onView])

  const setColumns = (cols: ColumnId[]) => {
    saveColumns(cols, hasAdvisers)
    onView({ ...view, cols: columnsParam(cols, hasAdvisers) }, { firstPage: false })
  }
  const setSort = (sort: string | null) => onView({ ...view, sort }, { firstPage: true })
  const changeDensity = (d: Density) => {
    saveDensity(d)
    setDensity(d)
  }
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

  if (search.isPending) return <p className="panel state">Searching…</p>
  if (search.isError) return <p className="panel state error">Search failed: {search.error.message}</p>

  const { total } = search.data
  const pager = (
    <Pager page={search.data.page} pageCount={pageCount} pageSize={search.data.page_size} total={total} onPage={goTo} />
  )
  return (
    <section ref={top} className={search.isPlaceholderData ? 'panel list stale' : 'panel list'} aria-busy={search.isFetching}>
      <div className="list-head">
        <h2 className="panel-title">Firms</h2>
        <p className="count">
          <strong>{total.toLocaleString('en-GB')}</strong> {total === 1 ? 'firm' : 'firms'}
          {q ? <> matching “{q}”</> : filtered ? ' matching the filters' : ''}
        </p>
        <div className="list-tools">
          {total > 0 && pager}
          <SortMenu q={q} sort={view.sort} hasAdvisers={hasAdvisers} onSort={setSort} />
          <ColumnsMenu columns={columns} density={density} onColumns={setColumns} onDensity={changeDensity} hasAdvisers={hasAdvisers} />
        </div>
      </div>
      {search.data.page === 1 && (
        <PeopleResults q={q} people={search.data.people} total={search.data.people_total ?? 0} />
      )}
      {!q && total > 0 && (
        <p className="muted small hint">
          Type a firm name, FRN, postcode or location to search. ↑/↓ to move, Enter to open, PageUp/PageDown to change page.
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
                onClick={() => onFilters({ ...filters, network: [], region: [], type: [], status: [], service: [], business: [], has_location: null })}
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
            search={listSearch(q, filters, 1, view)}
            onPageStep={(d) => goTo(page + d)}
            columns={columns}
            density={density}
            sort={view.sort}
            onSort={setSort}
            hasAdvisers={hasAdvisers}
          />
          {pageCount > 1 && <div className="list-foot">{pager}</div>}
        </>
      )}
    </section>
  )
}
