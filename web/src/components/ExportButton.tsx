import { useState } from 'react'
import { useFilteredTotal } from '../api/hooks'
import { type Filters, toParams } from '../filters'

/** Local date as YYYY-MM-DD. */
function today(): string {
  const d = new Date()
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
}

interface Props {
  filters: Filters
  /** Button text before the count; default "Export CSV". */
  label?: string
  /** File name before the date; default "fca-market-map". */
  fileName?: string
  /** Tooltip. */
  title?: string
  /** The list's sort ("name", "advisers_desc", ...): rows come in that
   *  order. Without one (or relevance) they come by FRN. */
  sort?: string | null
}

/** "Export CSV (N firms)": downloads /api/export.csv for the current filters
 *  (search text is not applied), saved as fca-market-map-YYYY-MM-DD.csv. */
export function ExportButton({
  filters,
  label = 'Export CSV',
  fileName = 'fca-market-map',
  title = 'All firms matching the filters, as CSV, in the list’s sort order. The search text is not applied.',
  sort = null,
}: Props) {
  const total = useFilteredTotal(filters)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const download = async () => {
    setBusy(true)
    setError(null)
    try {
      const params = toParams('', filters)
      if (sort && sort !== 'relevance') params.set('sort', sort)
      const res = await fetch(`/api/export.csv?${params}`)
      if (!res.ok) throw new Error(`HTTP ${res.status}`)
      const url = URL.createObjectURL(await res.blob())
      const a = document.createElement('a')
      a.href = url
      a.download = `${fileName}-${today()}.csv`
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

  const n = total === undefined ? '…' : total.toLocaleString('en-GB')
  return (
    <span className="export">
      <button
        type="button"
        className="btn"
        onClick={download}
        disabled={busy || total === 0}
        title={title}
      >
        {busy ? 'Exporting…' : `${label} (${n} ${total === 1 ? 'firm' : 'firms'})`}
      </button>
      {error && (
        <span className="error small" role="alert">
          {error}
        </span>
      )}
    </span>
  )
}
