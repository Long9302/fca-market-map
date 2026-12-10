// The Best prospects table's page lives in the overview URL
// (`prospects_page=3`), so a shared link opens on it and Back returns to it.
// It isn't a filter: changing a filter rebuilds the URL without it (page 1),
// and it's left out of the remembered list search.

export const PROSPECTS_PAGE_KEY = 'prospects_page'

/** The 1-based page in a query string; 1 when missing or not a whole number. */
export function prospectsPageOf(search: string): number {
  const n = Number(new URLSearchParams(search).get(PROSPECTS_PAGE_KEY))
  return Number.isInteger(n) && n >= 1 ? n : 1
}

/** The query string with `page` set (left out for page 1). */
export function withProspectsPage(search: string, page: number): string {
  const p = new URLSearchParams(search)
  p.delete(PROSPECTS_PAGE_KEY)
  if (page > 1) p.set(PROSPECTS_PAGE_KEY, String(page))
  return p.size ? `?${p}` : ''
}

/** Which prospect list is open (`prospects_tab=winback`); best by default. */
export const PROSPECTS_TAB_KEY = 'prospects_tab'
export type ProspectsTab = 'true' | 'winback' | 'expand' | 'checkins'

export function prospectsTabOf(search: string): ProspectsTab {
  const t = new URLSearchParams(search).get(PROSPECTS_TAB_KEY)
  return t === 'winback' || t === 'expand' || t === 'checkins' ? t : 'true'
}

/** The query string with the tab set (left out for best prospects) and the
 *  page reset. */
export function withProspectsTab(search: string, tab: ProspectsTab): string {
  const p = new URLSearchParams(withProspectsPage(search, 1))
  p.delete(PROSPECTS_TAB_KEY)
  if (tab !== 'true') p.set(PROSPECTS_TAB_KEY, tab)
  return p.size ? `?${p}` : ''
}

/** Best prospects narrowed to DA or AR firms (`prospects_type=da`). */
export const PROSPECTS_TYPE_KEY = 'prospects_type'

export function prospectsTypeOf(search: string): 'da' | 'ar' | null {
  const t = new URLSearchParams(search).get(PROSPECTS_TYPE_KEY)
  return t === 'da' || t === 'ar' ? t : null
}

/** The query string with the type set (left out for all) and the page reset. */
export function withProspectsType(search: string, t: 'da' | 'ar' | null): string {
  const p = new URLSearchParams(withProspectsPage(search, 1))
  p.delete(PROSPECTS_TYPE_KEY)
  if (t) p.set(PROSPECTS_TYPE_KEY, t)
  return p.size ? `?${p}` : ''
}

/** The query string without the prospects page or tab. */
export const stripProspectsPage = (search: string) => withProspectsType(withProspectsTab(search, 'true'), null)
