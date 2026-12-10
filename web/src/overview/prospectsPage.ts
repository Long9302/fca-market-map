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

/** The query string without the prospects page. */
export const stripProspectsPage = (search: string) => withProspectsPage(search, 1)
