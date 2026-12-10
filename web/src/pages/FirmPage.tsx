import { useFirm, useMeta } from '../api/hooks'
import { ApiError } from '../api/client'
import { FirmDetails } from '../firm/FirmDetails'
import { ResultsNav } from '../firm/ResultsNav'
import { Link } from '../components/Link'
import { currentMapBack, currentResults } from '../resultsContext'
import { NotFound } from './NotFound'

export function FirmPage({ frn }: { frn: string }) {
  const firm = useFirm(frn)
  const meta = useMeta()
  // Set only when opened from the results list (or stepped to from here).
  const ctx = currentResults()
  // Set when opened from the map: back to the same position and filters.
  const mapBack = ctx ? null : currentMapBack()

  if (firm.isError && firm.error instanceof ApiError && firm.error.status === 404) {
    return <NotFound what={`No firm with FRN ${frn} in the data.`} />
  }
  return (
    <main className="page firm-page">
      <article className="sheet">
        {ctx && <ResultsNav ctx={ctx} frn={frn} />}
        {mapBack && (
          <nav className="results-nav" aria-label="Results">
            <Link href={mapBack} className="back">
              ← Back to results
            </Link>
          </nav>
        )}
        {firm.isPending && <p className="state">Loading firm {frn}…</p>}
        {firm.isError && <p className="state error">Could not load firm {frn}: {firm.error.message}</p>}
        {firm.data && <FirmDetails firm={firm.data} nearby obsidian={meta.data?.obsidian} />}
      </article>
    </main>
  )
}
