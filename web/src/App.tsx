import { useCallback, useEffect, useRef } from 'react'
import { Banner } from './components/Banner'
import type { ListNav } from './components/SearchBox'
import { TopBar } from './components/TopBar'
import { fromSearch, listSearch, type Filters } from './filters'
import { lastListSearch, rememberListSearch } from './lastList'
import { FirmPage } from './pages/FirmPage'
import { ListPage } from './pages/ListPage'
import { NotFound } from './pages/NotFound'
import { TAB_PATHS, matchRoute, navigate, useLocation } from './router'

export default function App() {
  const { pathname, search } = useLocation()
  const route = matchRoute(pathname)
  const nav = useRef<ListNav>(null)
  const onList = route.page === 'list'

  // Off the list page, the search box and back links use the last list query.
  const listSearchNow = onList ? search : lastListSearch()
  const { q, filters, page } = fromSearch(listSearchNow)
  const listTab = onList ? route.tab : 'list'

  useEffect(() => {
    if (onList) rememberListSearch(search)
  }, [onList, search])

  // A new search or filter starts again at page 1. Filters keep the tab;
  // searching shows the List (the search text only applies there).
  const go = (nextQ: string, nextFilters: Filters, replace: boolean, path = TAB_PATHS[listTab]) =>
    navigate(path + listSearch(nextQ, nextFilters), { replace: replace && onList && path === pathname })
  const path = TAB_PATHS[listTab]
  const onPage = useCallback(
    (p: number, opts: { replace?: boolean } = {}) => {
      const { q, filters } = fromSearch(window.location.search)
      navigate(path + listSearch(q, filters, p), opts)
    },
    [path],
  )

  return (
    <div className="app">
      <Banner />
      <TopBar
        q={q}
        nav={nav}
        homeHref={'/' + listSearchNow}
        // Typing replaces the history entry; from a firm page it goes back to the list.
        onSearch={(next) => go(next, filters, true, TAB_PATHS.list)}
      />
      {route.page === 'list' && (
        <ListPage
          tab={route.tab}
          q={q}
          filters={filters}
          page={page}
          search={search}
          onFilters={(f) => go(q, f, false)}
          onPage={onPage}
          nav={nav}
        />
      )}
      {route.page === 'firm' && <FirmPage key={route.frn} frn={route.frn} />}
      {route.page === 'not-found' && <NotFound />}
    </div>
  )
}
