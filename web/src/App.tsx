import { useEffect, useRef } from 'react'
import { Banner } from './components/Banner'
import type { ListNav } from './components/SearchBox'
import { TopBar } from './components/TopBar'
import { fromSearch, toParams, type Filters } from './filters'
import { lastListSearch, rememberListSearch } from './lastList'
import { FirmPage } from './pages/FirmPage'
import { ListPage } from './pages/ListPage'
import { NotFound } from './pages/NotFound'
import { TAB_PATHS, matchRoute, navigate, useLocation } from './router'

const query = (p: URLSearchParams) => (p.size ? `?${p}` : '')

export default function App() {
  const { pathname, search } = useLocation()
  const route = matchRoute(pathname)
  const nav = useRef<ListNav>(null)
  const onList = route.page === 'list'

  // Off the list page, the search box and back links use the last list query.
  const listSearch = onList ? search : lastListSearch()
  const { q, filters } = fromSearch(listSearch)
  const listTab = onList ? route.tab : 'list'

  useEffect(() => {
    if (onList) rememberListSearch(search)
  }, [onList, search])

  const go = (nextQ: string, nextFilters: Filters, replace: boolean) =>
    navigate(TAB_PATHS[listTab] + query(toParams(nextQ, nextFilters)), { replace: replace && onList })

  return (
    <div className="app">
      <Banner />
      <TopBar
        q={q}
        nav={nav}
        homeHref={'/' + listSearch}
        // Typing replaces the history entry; from a firm page it goes back to the list.
        onSearch={(next) => go(next, filters, true)}
      />
      {route.page === 'list' && (
        <ListPage
          tab={route.tab}
          q={q}
          filters={filters}
          search={search}
          onFilters={(f) => go(q, f, false)}
          nav={nav}
        />
      )}
      {route.page === 'firm' && <FirmPage key={route.frn} frn={route.frn} backHref={'/' + listSearch} />}
      {route.page === 'not-found' && <NotFound />}
    </div>
  )
}
