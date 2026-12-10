import { visibleServices } from './text'
// Filters live in the page URL's query string, using the same keys as the
// API (/api/search, /api/map, ...), so a filtered view can be bookmarked.

export interface Filters {
  network: string[]
  region: string[]
  type: string[]
  service: string[]
  /** Advice focus: "pure" (Pure advice) or "mixed" (Advice + other services). */
  business: string[]
  /** null = any. */
  has_location: boolean | null
  /** Adviser size bands (FCA client-facing count), e.g. "2-5". */
  advisers: string[]
  /** One prospect list: true (best prospects), "winback" (former
   *  Obsidian customers) or "expand" (customers with room to grow). */
  prospects: ProspectsValue
  /** Network changes from the FCA AR lists: "joined_6m", "left_12m".
   *  Optional so older saved filters still type-check. */
  network_change?: string[]
  /** Obsidian status: customer, signing_up, former, none. Optional, as above. */
  obsidian?: string[]
  /** A firm's FRN: placed firms within 10 miles of it. */
  near?: string
  /** An event's id (from Notifications): placed firms within 20 miles of it. */
  event?: number
}

export type ProspectsValue = boolean | 'winback' | 'expand'

/** The Obsidian filter's values and labels, in order. */
export const OBSIDIAN_LABELS: Record<string, string> = {
  customer: 'Customer',
  signing_up: 'Signing up',
  former: 'Former customer',
  none: 'Not a customer',
}

/** The prospect lists' labels. */
export const PROSPECT_LABELS: Record<string, string> = {
  true: 'Best prospects',
  winback: 'Win back: former Obsidian customers',
  expand: 'Expand: customers with more advisers to add',
}

/** The network change filter's values and their labels. */
export const NETWORK_CHANGES: Record<string, string> = {
  joined_6m: 'Joined a network in the last 6 months',
  left_12m: 'Left a network in the last 12 months',
}

/** Filters on size (set from the overview's charts). The seed's headcount
 *  is never a filter. */
export type SizeKey = 'advisers'
export const SIZE_KEYS: SizeKey[] = ['advisers']
export const SIZE_BANDS = ['1', '2-5', '6-10', '11-50', '50+']

/** A band label as the API gives it ("2–5") to its filter value ("2-5"). */
export const bandValue = (band: string) => band.replace('–', '-')

export type ListKey = 'network' | 'region' | 'type' | 'service' | 'business'
export const LIST_KEYS: ListKey[] = ['network', 'region', 'type', 'service', 'business']

/** The Business filter's options, as /api/filters lists them. */
export const BUSINESS_LABELS: Record<string, string> = { pure: 'Pure advice', mixed: 'Advice + other services' }

export const DEFAULT_FILTERS: Filters = {
  network: [],
  region: [],
  type: [],
  service: [],
  business: [],
  has_location: null,
  advisers: [],
  prospects: false,
}

/** `prospects` from a URL: true ("advisers" / "headcount" from old links),
 *  "winback" or "expand"; anything else is false. */
function prospectsOf(v: string | null): ProspectsValue {
  const s = v?.toLowerCase() ?? null
  if (s === 'winback' || s === 'expand') return s
  return s === 'advisers' || s === 'headcount' || parseBool(s) === true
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
 *  the same view: `sort` (e.g. "name", "-town", "advisers_desc"; null is
 *  relevance) and the optional columns
 *  (`cols`, comma-separated ids; null = not in the URL). Not filters: only
 *  /api/search gets `sort`; nothing else gets either. */
export interface ListView {
  sort: string | null
  cols: string | null
}
export const NO_VIEW: ListView = { sort: null, cols: null }
/** Column sorts: "name" A–Z, "-name" Z–A, and the same for town and network. */
export const SORT_KEYS = ['name', 'town', 'network'] as const
export type SortKey = (typeof SORT_KEYS)[number]
export const ADVISER_SORTS = ['advisers_desc', 'advisers_asc'] as const

/** A known sort, else null. "relevance" is the default, so null too. */
const validSort = (v: string | null) =>
  v && ((ADVISER_SORTS as readonly string[]).includes(v) || (SORT_KEYS as readonly string[]).includes(v.replace(/^-/, '')))
    ? v
    : null

/** The order actually used: the sort, else relevance when searching and
 *  name A–Z when not. */
export const effectiveSort = (q: string, sort: string | null): string => sort ?? (q.trim() ? 'relevance' : 'name')

/** Reads `q`, the filters, the list page and view from a query string;
 *  unknown keys are ignored (e.g. `active_only`, `headcount` and `focus`
 *  from old links: closed firms aren't loaded, the seed's headcount isn't
 *  used, and advice focus is now `business`). */
export function fromSearch(search: string): { q: string; filters: Filters; page: number; view: ListView } {
  const p = new URLSearchParams(search)
  const list = (key: ListKey) =>
    p
      .getAll(key)
      .flatMap((v) => (key === 'network' ? v.split(',') : [v]))
      .map((v) => v.trim())
      .filter(Boolean)
  const bands = (key: 'advisers') =>
    p
      .getAll(key)
      .flatMap((v) => v.split(','))
      .map((v) => bandValue(v.trim()))
      .filter((v) => SIZE_BANDS.includes(v))
  const changes = p.getAll('network_change').filter((v) => v in NETWORK_CHANGES)
  const obsidian = p
    .getAll('obsidian')
    .flatMap((v) => v.split(','))
    .map((v) => v.trim().toLowerCase())
    .filter((v) => v in OBSIDIAN_LABELS)
  const near = p.get('near')?.trim()
  const event = Number(p.get('event'))
  return {
    q: p.get('q')?.trim() ?? '',
    page: Math.max(1, Math.floor(Number(p.get('page'))) || 1),
    view: { sort: validSort(p.get('sort')), cols: p.get('cols') },
    filters: {
      // FRNs are digits; demo IDs look like DEMO-N001.
      network: list('network').filter((v) => /^(\d+|DEMO-[A-Z0-9]+)$/i.test(v)),
      region: list('region'),
      type: list('type'),
      // The regulatory status filter was dropped: old links' status= is ignored.
      // Hidden services (Other) aren't offered: old links' service=OTHER is ignored.
      service: visibleServices(list('service')),
      business: list('business').filter((v) => v in BUSINESS_LABELS),
      has_location: parseBool(p.get('has_location')),
      advisers: bands('advisers'),
      prospects: prospectsOf(p.get('prospects')),
      // Only when set, so filters without it compare equal to the defaults.
      ...(changes.length ? { network_change: changes } : {}),
      ...(obsidian.length ? { obsidian } : {}),
      ...(near && /^[A-Za-z0-9-]{1,20}$/.test(near) ? { near } : {}),
      ...(Number.isInteger(event) && event > 0 ? { event } : {}),
    },
  }
}

/** Query parameters for the API's filters (and the page URL without a page).
 *  Defaults are left out. */
export function toParams(q: string, f: Filters): URLSearchParams {
  const p = new URLSearchParams()
  if (q.trim()) p.set('q', q.trim())
  for (const key of LIST_KEYS) for (const v of f[key]) p.append(key, v)
  if (f.has_location !== null) p.set('has_location', String(f.has_location))
  for (const key of SIZE_KEYS) for (const v of f[key]) p.append(key, v)
  if (f.prospects) p.set('prospects', String(f.prospects))
  for (const v of f.network_change ?? []) p.append('network_change', v)
  for (const v of f.obsidian ?? []) p.append('obsidian', v)
  if (f.near) p.set('near', f.near)
  if (f.event) p.set('event', String(f.event))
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
    (f.has_location === null ? 0 : 1) +
    SIZE_KEYS.reduce((n, k) => n + f[k].length, 0) +
    (f.prospects ? 1 : 0) +
    (f.network_change?.length ?? 0) +
    (f.obsidian?.length ?? 0) +
    (f.near ? 1 : 0) +
    (f.event ? 1 : 0)
  )
}
