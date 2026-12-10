import { useEffect, useRef, useState } from 'react'
import type { Firm } from '../api/types'
import { copyText } from '../clipboard'
import { crmText, detailsText, firmPhone, firmWebsite, telHref } from './brief'

/** Call (only with a phone), Website (only with one; new tab), Copy
 *  details and Copy for CRM. */
export function BriefActions({ firm }: { firm: Firm }) {
  const phone = firmPhone(firm)
  const website = firmWebsite(firm)
  return (
    <div className="brief-actions" role="group" aria-label="Actions">
      {phone && (
        <a className="btn primary" href={telHref(phone)}>
          Call {phone}
        </a>
      )}
      {website && (
        <a className="btn" href={website} target="_blank" rel="noopener noreferrer">
          Website <span aria-hidden="true">↗</span>
          <span className="visually-hidden">(opens in a new tab)</span>
        </a>
      )}
      <CopyButton label="Copy details" text={() => detailsText(firm)} />
      <CopyButton label="Copy for CRM" text={() => crmText(firm)} />
    </div>
  )
}

/** A copy button that says "Copied" for a moment. If the clipboard can't
 *  be used, the text appears selected in a box to copy by hand. */
function CopyButton({ label, text }: { label: string; text: () => string }) {
  const [state, setState] = useState<'idle' | 'copied' | 'manual'>('idle')
  const [shown, setShown] = useState('')
  const box = useRef<HTMLTextAreaElement>(null)

  useEffect(() => {
    if (state !== 'copied') return
    const t = setTimeout(() => setState('idle'), 2000)
    return () => clearTimeout(t)
  }, [state])
  useEffect(() => {
    if (state === 'manual') {
      box.current?.focus()
      box.current?.select()
    }
  }, [state])

  const copy = async () => {
    const value = text()
    setShown(value)
    setState((await copyText(value)) ? 'copied' : 'manual')
  }
  return (
    <span className="copy">
      <button type="button" className="btn" onClick={copy}>
        {label}
      </button>
      <span role="status" className="small copy-status">
        {state === 'copied' ? 'Copied' : ''}
      </span>
      {state === 'manual' && (
        <span className="copy-manual">
          <textarea
            ref={box}
            readOnly
            value={shown}
            rows={Math.min(12, shown.split('\n').length)}
            aria-label={`${label}: select all and copy`}
            onFocus={(e) => e.currentTarget.select()}
          />
          <span className="muted small">Press Ctrl+C (⌘C on a Mac) to copy.</span>
          <button type="button" className="link-button small" onClick={() => setState('idle')}>
            Close
          </button>
        </span>
      )}
    </span>
  )
}
