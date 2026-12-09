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
  /** Adviser size bands (FCA client-facing count), e.g. "2-5". */
  advisers: string[]
  /** Headcount size bands (seed estimate), e.g. "2-5". */
  headcount: string[]
  /** Advice focus: "pure" or "mixed". */
  focus: string[]
  /** Only best prospects, sized by this measure; null = all firms. */
  prospects: Measure | null
}

/** The two size measures; never mixed in one chart or filter. */
export type Measure = 'advisers' | 'headcount'

/** Filters on size and advice focus (set from the overview's charts). */
export type SizeKey = 'advisers' | 'headcount' | 'focus'
export const SIZE_KEYS: SizeKey[] = ['advisers', 'headcount', 'focus']
export const SIZE_BANDS = ['1', '2-5', '6-10', '11-50', '50+']

/** A band label as the API gives it ("2–5") to its filter value ("2-5"). */
export const bandValue = (band: string) => band.replace('–', '-')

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
  advisers: [],
  headcount: [],
  focus: [],
  prospects: null,
}

function measureOf(v: string | null): Measure | null {
  return v === 'advisers' || v === 'headcount' ? v : null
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
  const bands = (key: 'advisers' | 'headcount') =>
    p
      .getAll(key)
      .flatMap((v) => v.split(','))
      .map((v) => bandValue(v.trim()))
      .filter((v) => SIZE_BANDS.includes(v))
  return {
    q: p.get('q')?.trim() ?? '',
    page: Math.max(1, Math.floor(Number(p.get('page'))) || 1),
    view: { sort: validSort(p.get('sort')), cols: p.get('cols') },
    filters: {
      // FRNs are digits; demo IDs look like DEMO-N001.
      network: list('network').filter((v) => /^(\d+|DEMO-[A-Z0-9]+)$/i.test(v)),
      region: list('region'),
      type: list('type'),
      status: list('status'),
      service: list('service'),
      active_only: parseBool(p.get('active_only')) ?? true,
      has_location: parseBool(p.get('has_location')),
      advisers: bands('advisers'),
      headcount: bands('headcount'),
      focus: p.getAll('focus').filter((v) => v === 'pure' || v === 'mixed'),
      prospects: measureOf(p.get('prospects')),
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
  for (const key of SIZE_KEYS) for (const v of f[key]) p.append(key, v)
  if (f.prospects) p.set('prospects', f.prospects)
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
    SIZE_KEYS.reduce((n, k) => n + f[k].length, 0) +
    (f.prospects ? 1 : 0)
  )
}
