import { useState } from 'react'
import { useFilteredTotal } from '../api/hooks'
import { type Filters, toParams } from '../filters'

/** Local date as YYYY-MM-DD. */
function today(): string {
  const d = new Date()
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
}

/** "Export CSV (N firms)": downloads /api/export.csv for the current filters
 *  (search text is not applied), saved as fca-market-map-YYYY-MM-DD.csv. */
export function ExportButton({ filters }: { filters: Filters }) {
  const total = useFilteredTotal(filters)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const download = async () => {
    setBusy(true)
    setError(null)
    try {
      const res = await fetch(`/api/export.csv?${toParams('', filters)}`)
      if (!res.ok) throw new Error(`HTTP ${res.status}`)
      const url = URL.createObjectURL(await res.blob())
      const a = document.createElement('a')
      a.href = url
      a.download = `fca-market-map-${today()}.csv`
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
        className="export-button"
        onClick={download}
        disabled={busy || total === 0}
        title="All firms matching the filters, as CSV. The search text is not applied."
      >
        {busy ? 'Exporting…' : `Export CSV (${n} ${total === 1 ? 'firm' : 'firms'})`}
      </button>
      {error && (
        <span className="error small" role="alert">
          {error}
        </span>
      )}
    </span>
  )
}
