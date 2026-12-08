// Filters live in the page URL's query string, using the same keys as the
// API (/api/search, /api/map, ...), so a filtered view can be bookmarked.

export interface Filters {
  network: string[]
  region: string[]
  type: string[]
  status: string[]
  service: string[]
  /** Default true: hide closed firms ("unknown" still shows). */
  active_only: boolean
  /** null = any. */
  has_location: boolean | null
}

export type ListKey = 'network' | 'region' | 'type' | 'status' | 'service'
export const LIST_KEYS: ListKey[] = ['network', 'region', 'type', 'status', 'service']

export const DEFAULT_FILTERS: Filters = {
  network: [],
  region: [],
  type: [],
  status: [],
  service: [],
  active_only: true,
  has_location: null,
}

function parseBool(v: string | null): boolean | null {
  if (v === null) return null
  const s = v.toLowerCase()
  if (s === 'true' || s === '1' || s === 'yes') return true
  if (s === 'false' || s === '0' || s === 'no') return false
  return null
}

/** Results per page in the list (the API default). */
export const PAGE_SIZE = 50

/** Reads `q`, the filters and the list page from a query string; unknown
 *  keys are ignored. */
export function fromSearch(search: string): { q: string; filters: Filters; page: number } {
  const p = new URLSearchParams(search)
  const list = (key: ListKey) =>
    p
      .getAll(key)
      .flatMap((v) => (key === 'network' ? v.split(',') : [v]))
      .map((v) => v.trim())
      .filter(Boolean)
  return {
    q: p.get('q')?.trim() ?? '',
    page: Math.max(1, Math.floor(Number(p.get('page'))) || 1),
    filters: {
      network: list('network').filter((v) => /^\d+$/.test(v)),
      region: list('region'),
      type: list('type'),
      status: list('status'),
      service: list('service'),
      active_only: parseBool(p.get('active_only')) ?? true,
      has_location: parseBool(p.get('has_location')),
    },
  }
}

/** Query parameters for the API's filters (and the page URL without a page).
 *  Defaults are left out. */
export function toParams(q: string, f: Filters): URLSearchParams {
  const p = new URLSearchParams()
  if (q.trim()) p.set('q', q.trim())
  for (const key of LIST_KEYS) for (const v of f[key]) p.append(key, v)
  if (!f.active_only) p.set('active_only', 'false')
  if (f.has_location !== null) p.set('has_location', String(f.has_location))
  return p
}

/** The list's query string: filters, plus `page` when not the first. */
export function listSearch(q: string, f: Filters, page = 1): string {
  const p = toParams(q, f)
  if (page > 1) p.set('page', String(page))
  return p.size ? `?${p}` : ''
}

/** The 1-based list page holding the 0-based result `index`. */
export const pageOf = (index: number) => Math.floor(index / PAGE_SIZE) + 1

export function activeFilterCount(f: Filters): number {
  return (
    LIST_KEYS.reduce((n, k) => n + f[k].length, 0) +
    (f.active_only ? 0 : 1) +
    (f.has_location === null ? 0 : 1)
  )
}
