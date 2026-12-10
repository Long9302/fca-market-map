import { useCallback, useEffect, useRef, useState } from 'react'
import { useFirm, useNotifications } from './api/hooks'
import { Banner } from './components/Banner'
import { ExportButton } from './components/ExportButton'
import { PeopleExportButton } from './components/PeopleExportButton'
import type { ListNav } from './components/SearchBox'
import { Sidebar } from './components/Sidebar'
import { type Crumb, TopBar } from './components/TopBar'
import { fromSearch, listSearch, type Filters } from './filters'
import { registerSearchUrl } from './firm/register'
import { lastListSearch, rememberListSearch } from './lastList'
import { stripMapView } from './map/mapPosition'
import { stripProspectsPage } from './overview/prospectsPage'
import { FirmPage } from './pages/FirmPage'
import { PersonPage } from './pages/PersonPage'
import { ListPage } from './pages/ListPage'
import { NotFound } from './pages/NotFound'
import { NotificationsPage } from './pages/NotificationsPage'
import { unreadCount, useReadState } from './notifications/state'
import { TAB_PATHS, type Tab, matchRoute, navigate, useLocation } from './router'

const VIEW_NAMES: Record<Tab, string> = { list: 'Search', map: 'Map', overview: 'Overview' }
const COLLAPSED_KEY = 'sidebar-collapsed'

function initiallyCollapsed(): boolean {
  try {
    return window.localStorage.getItem(COLLAPSED_KEY) === '1'
  } catch {
    return false
  }
}

export default function App() {
  const { pathname, search } = useLocation()
  const route = matchRoute(pathname)
  const nav = useRef<ListNav>(null)
  const onList = route.page === 'list'
  const [collapsed, setCollapsed] = useState(initiallyCollapsed)
  const notifications = useNotifications()
  const readState = useReadState()
  const unread = notifications.data ? unreadCount(notifications.data.items, readState) : 0

  // Off the list page, the search box and back links use the last list query.
  // The map's position stays with the map (its URL and sessionStorage).
  const listSearchNow = onList ? stripProspectsPage(stripMapView(search)) : lastListSearch()
  const { q, filters, page, view } = fromSearch(listSearchNow)
  const listTab = onList ? route.tab : 'list'

  useEffect(() => {
    if (onList) rememberListSearch(stripProspectsPage(stripMapView(search)))
  }, [onList, search])

  const toggleSidebar = () =>
    setCollapsed((c) => {
      try {
        window.localStorage.setItem(COLLAPSED_KEY, c ? '0' : '1')
      } catch {
        // Private mode etc.: the choice just isn't remembered.
      }
      return !c
    })

  // A new search or filter starts again at page 1. Filters keep the view;
  // searching shows the Search view (the search text only applies there).
  // The list's view (sort, columns) carries over.
  const go = (nextQ: string, nextFilters: Filters, replace: boolean, path = TAB_PATHS[listTab]) =>
    navigate(path + listSearch(nextQ, nextFilters, 1, view), { replace: replace && onList && path === pathname })
  const path = TAB_PATHS[listTab]
  const onPage = useCallback(
    (p: number, opts: { replace?: boolean } = {}) => {
      const { q, filters, view } = fromSearch(window.location.search)
      navigate(path + listSearch(q, filters, p, view), opts)
    },
    [path],
  )

  const firmsHref = TAB_PATHS[listTab] + listSearchNow
  const crumbs: Crumb[] =
    route.page === 'list'
      ? [{ label: 'Firms', href: TAB_PATHS.list + listSearchNow }, { label: VIEW_NAMES[route.tab] }]
      : route.page === 'firm'
        ? [{ label: 'Firms', href: firmsHref }, { label: <FirmName frn={route.frn} /> }]
        : route.page === 'notifications'
          ? [{ label: 'Firms', href: firmsHref }, { label: 'Notifications' }]
          : [{ label: 'Firms', href: firmsHref }, { label: 'Not found' }]

  const actions =
    route.page === 'list' ? (
      <>
        <ExportButton filters={filters} sort={view.sort} />
        <PeopleExportButton filters={filters} />
      </>
    ) : route.page === 'firm' ? (
      <a className="btn" href={registerSearchUrl(route.frn)} target="_blank" rel="noopener noreferrer">
        View on FCA Register <span aria-hidden="true">↗</span>
        <span className="visually-hidden"> (opens in a new tab)</span>
      </a>
    ) : null

  return (
    <div className={collapsed ? 'shell shell-collapsed' : 'shell'}>
      <Sidebar
        current={onList ? route.tab : route.page === 'notifications' ? 'notifications' : null}
        search={listSearchNow}
        collapsed={collapsed}
        onToggle={toggleSidebar}
        unread={unread}
      />
      <div className="shell-main">
        <header className="chrome">
          <TopBar
            crumbs={crumbs}
            q={q}
            nav={nav}
            actions={actions}
            // Typing replaces the history entry; from a firm page it goes back to the list.
            onSearch={(next) => go(next, filters, true, TAB_PATHS.list)}
          />
          <Banner />
        </header>
        {route.page === 'list' && (
          <ListPage
            tab={route.tab}
            q={q}
            filters={filters}
            page={page}
            onFilters={(f) => go(q, f, false)}
            onPage={onPage}
            view={view}
            onView={(next, { firstPage }) =>
              navigate(TAB_PATHS[listTab] + listSearch(q, filters, firstPage ? 1 : page, next), { replace: !firstPage })
            }
            nav={nav}
          />
        )}
        {route.page === 'firm' && <FirmPage key={route.frn} frn={route.frn} />}
        {route.page === 'person' && <PersonPage key={route.irn} irn={route.irn} />}
        {route.page === 'notifications' && <NotificationsPage />}
        {route.page === 'not-found' && <NotFound />}
      </div>
    </div>
  )
}

/** The firm's name for the breadcrumb (shares the firm page's query). */
function FirmName({ frn }: { frn: string }) {
  const firm = useFirm(frn)
  return <>{firm.data?.name ?? `FRN ${frn}`}</>
}
