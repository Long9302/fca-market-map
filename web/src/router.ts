// A very small history-API router: three list tabs and the firm page.
import { useSyncExternalStore } from 'react'

const EVENT = 'app:navigate'

function subscribe(cb: () => void) {
  window.addEventListener('popstate', cb)
  window.addEventListener(EVENT, cb)
  return () => {
    window.removeEventListener('popstate', cb)
    window.removeEventListener(EVENT, cb)
  }
}

const snapshot = () => window.location.pathname + window.location.search

export function useLocation(): { pathname: string; search: string } {
  const href = useSyncExternalStore(subscribe, snapshot)
  const i = href.indexOf('?')
  return i < 0
    ? { pathname: href, search: '' }
    : { pathname: href.slice(0, i), search: href.slice(i) }
}

/** Go to `to`. `state` is kept with the history entry (it survives reload
 *  and Back/Forward, but not a shared link). */
export function navigate(to: string, opts: { replace?: boolean; state?: unknown } = {}) {
  if (to === snapshot() && opts.state === undefined) return
  const state = opts.state ?? null
  if (opts.replace) window.history.replaceState(state, '', to)
  else window.history.pushState(state, '', to)
  if (!opts.replace) window.scrollTo(0, 0)
  window.dispatchEvent(new Event(EVENT))
}

export type Route =
  | { page: 'list'; tab: Tab }
  | { page: 'firm'; frn: string }
  | { page: 'person'; irn: string }
  | { page: 'notifications' }
  | { page: 'not-found' }

export function matchRoute(pathname: string): Route {
  const path = pathname.replace(/\/+$/, '') || '/'
  if (path === '/') return { page: 'list', tab: 'list' }
  if (path === '/map') return { page: 'list', tab: 'map' }
  if (path === '/overview') return { page: 'list', tab: 'overview' }
  if (path === NOTIFICATIONS_PATH) return { page: 'notifications' }
  const firm = /^\/firm\/([^/]+)$/.exec(path)
  if (firm) return { page: 'firm', frn: decodeURIComponent(firm[1]) }
  const person = /^\/person\/([^/]+)$/.exec(path)
  if (person) return { page: 'person', irn: decodeURIComponent(person[1]) }
  return { page: 'not-found' }
}

export const NOTIFICATIONS_PATH = '/notifications'
export const firmPath = (frn: string) => `/firm/${encodeURIComponent(frn)}`
export const personPath = (irn: string) => `/person/${encodeURIComponent(irn)}`

export type Tab = 'list' | 'map' | 'overview'

export const TAB_PATHS: Record<Tab, string> = { list: '/', map: '/map', overview: '/overview' }
