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
  /** Default false: only firms offering advisory, retirement planning and
   *  investment (plus network stubs). True also shows the rest. */
  include_out_of_scope: boolean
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
  include_out_of_scope: false,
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

/** How the results list is shown, kept in its URL so a shared link shows
 *  the same view: `sort` (e.g. "name", "-town") and the optional columns
 *  (`cols`, comma-separated ids; null = not in the URL). Not filters: only
 *  /api/search gets `sort`; nothing else gets either. */
export interface ListView {
  sort: string | null
  cols: string | null
}
export const NO_VIEW: ListView = { sort: null, cols: null }
export const SORT_KEYS = ['name', 'town', 'network'] as const
export type SortKey = (typeof SORT_KEYS)[number]

const validSort = (v: string | null) =>
  v && (SORT_KEYS as readonly string[]).includes(v.replace(/^-/, '')) ? v : null

/** Reads `q`, the filters, the list page and view from a query string;
 *  unknown keys are ignored. */
export function fromSearch(search: string): { q: string; filters: Filters; page: number; view: ListView } {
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
    view: { sort: validSort(p.get('sort')), cols: p.get('cols') },
    filters: {
      network: list('network').filter((v) => /^\d+$/.test(v)),
      region: list('region'),
      type: list('type'),
      status: list('status'),
      service: list('service'),
      active_only: parseBool(p.get('active_only')) ?? true,
      has_location: parseBool(p.get('has_location')),
      include_out_of_scope: parseBool(p.get('include_out_of_scope')) ?? false,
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
  if (f.include_out_of_scope) p.set('include_out_of_scope', 'true')
  return p
}

/** The list's query string: filters, plus `page` when not the first, then
 *  the view (sort, columns) when set. */
export function listSearch(q: string, f: Filters, page = 1, view: ListView = NO_VIEW): string {
  const p = toParams(q, f)
  if (page > 1) p.set('page', String(page))
  if (view.sort) p.set('sort', view.sort)
  if (view.cols !== null) p.set('cols', view.cols)
  return p.size ? `?${p}` : ''
}

/** The 1-based list page holding the 0-based result `index`. */
export const pageOf = (index: number) => Math.floor(index / PAGE_SIZE) + 1

export function activeFilterCount(f: Filters): number {
  return (
    LIST_KEYS.reduce((n, k) => n + f[k].length, 0) +
    (f.active_only ? 0 : 1) +
    (f.has_location === null ? 0 : 1) +
    (f.include_out_of_scope ? 1 : 0)
  )
}
