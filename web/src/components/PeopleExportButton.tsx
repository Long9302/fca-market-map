import { useState } from 'react'
import { useMeta } from '../api/hooks'
import { type Filters, toParams } from '../filters'

/** Shown instead of the button when the data has no people. */
export const NO_PEOPLE =
  'People data comes from the FCA Register, which hasn’t been collected for this data yet.'

/** "Export people CSV": one row per person-to-firm link for the firms
 *  matching the filters. Without people (the seed version, before the FCA
 *  Register is collected) the button is disabled and says why. */
export function PeopleExportButton({ filters }: { filters: Filters }) {
  const meta = useMeta()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  if (!meta.data) return null
  if (meta.data.people === 0) {
    return (
      <span className="export">
        <button type="button" className="btn" disabled aria-describedby="no-people-note" title={NO_PEOPLE}>
          Export people CSV
        </button>
        <span id="no-people-note" className="muted small">
          {NO_PEOPLE}
        </span>
      </span>
    )
  }

  const download = async () => {
    setBusy(true)
    setError(null)
    try {
      const res = await fetch(`/api/people.csv?${toParams('', filters)}`)
      if (!res.ok) throw new Error(`HTTP ${res.status}`)
      const url = URL.createObjectURL(await res.blob())
      const a = document.createElement('a')
      a.href = url
      a.download = `fca-market-map-people-${new Date().toISOString().slice(0, 10)}.csv`
      document.body.append(a)
      a.click()
      a.remove()
      setTimeout(() => URL.revokeObjectURL(url), 1000)
    } catch (e) {
      setError(`Export failed: ${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }
  return (
    <span className="export">
      <button
        type="button"
        className="btn"
        onClick={download}
        disabled={busy}
        title="People at the firms matching the filters (one row per person and firm), from the FCA Register. The search text is not applied."
      >
        {busy ? 'Exporting…' : 'Export people CSV'}
      </button>
      {error && (
        <span className="error small" role="alert">
          {error}
        </span>
      )}
    </span>
  )
}
