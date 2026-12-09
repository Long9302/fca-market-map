// "Opened from the results": kept in the firm page's history entry, so the
// firm page can step through the same results. A firm link opened any other
// way (shared, typed, from a network's member list) has none.

export interface ResultsContext {
  /** The list's query string: search text and filters. */
  search: string
  /** 0-based position of this firm in the whole result set. */
  index: number
  /** Result count when the firm was opened. */
  total: number
}

export const withResults = (ctx: ResultsContext) => ({ results: ctx })

/** The results context of the current history entry, if any. */
export function currentResults(): ResultsContext | null {
  const r = (window.history.state as { results?: unknown } | null)?.results
  if (!r || typeof r !== 'object') return null
  const { search, index, total } = r as Record<string, unknown>
  if (typeof search !== 'string' || typeof index !== 'number' || typeof total !== 'number') return null
  if (!Number.isInteger(index) || index < 0) return null
  return { search, index, total }
}

/** A firm opened from the map: the map's URL (filters and position) is the
 *  way back. */
export const withMapBack = (href: string) => ({ mapBack: href })

/** The map URL to go back to from the current history entry, if any. */
export function currentMapBack(): string | null {
  const m = (window.history.state as { mapBack?: unknown } | null)?.mapBack
  return typeof m === 'string' && /^\/map(\?|$)/.test(m) ? m : null
}
