import { useSearch } from '../api/hooks'
import type { SearchResponse } from '../api/types'
import { Link } from '../components/Link'
import { fromSearch, listSearch, pageOf } from '../filters'
import { type ResultsContext, withResults } from '../resultsContext'
import { firmPath } from '../router'

/** FRN at 0-based result `index`, if `data` is the page holding it. */
function frnAt(data: SearchResponse | undefined, index: number): string | undefined {
  if (!data) return undefined
  return data.results[index - (data.page - 1) * data.page_size]?.frn
}

/** "‹ Previous · 12 of 75 · Next ›" through the results this firm was opened
 *  from (fetching neighbouring pages as needed), and "Back to results" to the
 *  page holding this firm. */
export function ResultsNav({ ctx, frn }: { ctx: ResultsContext; frn: string }) {
  const { q, filters, view } = fromSearch(ctx.search)
  const { index } = ctx
  const here = useSearch(q, filters, pageOf(index), true, view.sort)
  const prev = useSearch(q, filters, pageOf(Math.max(0, index - 1)), index > 0, view.sort)
  const next = useSearch(q, filters, pageOf(index + 1), true, view.sort)

  const total = here.data?.total ?? ctx.total
  // The results may have changed since (a rebuild): only step if this firm
  // is still at its place.
  const inPlace = !here.data || frnAt(here.data, index) === frn
  const prevFrn = index > 0 ? frnAt(prev.data, index - 1) : undefined
  const nextFrn = index + 1 < total ? frnAt(next.data, index + 1) : undefined
  const back = '/' + listSearch(q, filters, pageOf(index), view)
  const step = (to: string | undefined, i: number, text: string, rel: 'prev' | 'next') =>
    to && inPlace ? (
      <Link href={firmPath(to)} state={withResults({ ...ctx, index: i, total })} rel={rel} className="step">
        {text}
      </Link>
    ) : (
      <span className="step step-disabled" aria-disabled="true">
        {text}
      </span>
    )

  return (
    <nav className="results-nav" aria-label="Results">
      <Link href={back} className="back">
        ← Back to results
      </Link>
      {inPlace && (
        <span className="steps">
          {step(prevFrn, index - 1, '‹ Previous', 'prev')}
          <span className="muted" aria-hidden="true">·</span>
          <span aria-current="true">
            {(index + 1).toLocaleString('en-GB')} of {total.toLocaleString('en-GB')}
          </span>
          <span className="muted" aria-hidden="true">·</span>
          {step(nextFrn, index + 1, 'Next ›', 'next')}
        </span>
      )}
    </nav>
  )
}
