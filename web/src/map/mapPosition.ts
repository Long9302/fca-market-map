// The map's view (centre, zoom and display mode), kept in the map page's URL
// (`at=lat,lng,zoom`, `size=headcount`) so Back, "Back to results" and shared
// links open where the user left it, and in sessionStorage for when they come
// back through the sidebar's Map link (whose URL has only the filters).

import { UK_BOUNDS } from './style'

export interface MapPosition {
  latitude: number
  longitude: number
  zoom: number
}

export interface MapView {
  position: MapPosition
  /** Points sized by the headcount estimate (otherwise plain clusters). */
  sized: boolean
}

/** URL keys owned by the map; other views ignore and drop them. */
export const MAP_KEYS = ['at', 'size'] as const
const SIZED = 'headcount'
const STORAGE_KEY = 'map-view'
const [WEST, SOUTH, EAST, NORTH] = UK_BOUNDS

/** "53.48,-2.24,11.5" → a position, or null if it isn't one inside the map's bounds. */
export function parseAt(at: string | null): MapPosition | null {
  if (!at) return null
  const parts = at.split(',')
  if (parts.length !== 3 || parts.some((p) => p.trim() === '')) return null
  const [latitude, longitude, zoom] = parts.map(Number)
  if (![latitude, longitude, zoom].every(Number.isFinite)) return null
  if (latitude < SOUTH || latitude > NORTH || longitude < WEST || longitude > EAST) return null
  if (zoom < 0 || zoom > 22) return null
  return { latitude, longitude, zoom }
}

/** Short enough for a URL: about 10 m and a hundredth of a zoom level. */
export const formatAt = (p: MapPosition) =>
  [p.latitude.toFixed(4), p.longitude.toFixed(4), p.zoom.toFixed(2)].map((v) => String(Number(v))).join(',')

/** `search` with the map's view set (other keys kept, in order). */
export function withMapView(search: string, view: MapView): string {
  const p = new URLSearchParams(search)
  p.set('at', formatAt(view.position))
  if (view.sized) p.set('size', SIZED)
  else p.delete('size')
  return `?${p}`
}

/** `search` without the map's keys. */
export function stripMapView(search: string): string {
  const p = new URLSearchParams(search)
  for (const k of MAP_KEYS) p.delete(k)
  return p.size ? `?${p}` : ''
}

/** The view in a URL's query string, if it has a position. */
export function viewFromSearch(search: string): MapView | null {
  const p = new URLSearchParams(search)
  const position = parseAt(p.get('at'))
  return position ? { position, sized: p.get('size') === SIZED } : null
}

export function saveView(view: MapView) {
  try {
    window.sessionStorage.setItem(STORAGE_KEY, withMapView('', view))
  } catch {
    // Storage blocked (private mode etc.): only the URL remembers it.
  }
}

export function savedView(): MapView | null {
  try {
    return viewFromSearch(window.sessionStorage.getItem(STORAGE_KEY) ?? '')
  } catch {
    return null
  }
}

/** Where the map opens: the URL's view, else the last one this session,
 *  else null (fit the UK). */
export const initialView = (search: string): MapView | null => viewFromSearch(search) ?? savedView()
