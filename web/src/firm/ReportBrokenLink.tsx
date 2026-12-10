import { useState } from 'react'
import { api } from '../api/client'

/** "Report a broken link": records the FRN and the stored website in the
 *  local list (data/link-reports.csv), downloadable as CSV. Never requests
 *  the website itself. */
export function ReportBrokenLink({ frn, url }: { frn: string; url: string }) {
  const [state, setState] = useState<'idle' | 'sending' | 'done' | 'failed'>('idle')
  const send = async () => {
    setState('sending')
    try {
      await api.reportLink(frn, url)
      setState('done')
    } catch {
      setState('failed')
    }
  }
  return (
    <span className="report-link small">
      {state === 'done' ? (
        <span role="status">
          Reported. Thanks. <a href="/api/link-reports.csv" download>Download all reports (CSV)</a>
        </span>
      ) : (
        <>
          <button type="button" className="link-button small" onClick={send} disabled={state === 'sending'}>
            Report a broken link
          </button>
          {state === 'failed' && <span role="status"> Couldn’t record the report. Try again.</span>}
        </>
      )}
    </span>
  )
}
