import type { ReactNode } from 'react'
import type { ActiveState } from '../api/types'

export type Tone = 'ok' | 'off' | 'warn'

const STATE: Record<ActiveState, { tone: Tone; text: string; title: string }> = {
  active: { tone: 'ok', text: 'Active', title: 'Authorised or registered' },
  closed: { tone: 'off', text: 'Closed', title: 'No longer authorised' },
  unknown: { tone: 'warn', text: 'Status unknown', title: 'Authorisation status unknown (counted as active)' },
}

/** A small coloured dot before plain text. The dot is decorative: the text
 *  always says the same thing, so colour is never the only signal. */
export function Dot({ tone, children, title }: { tone: Tone; children: ReactNode; title?: string }) {
  return (
    <span className="dot-text" title={title}>
      <span className={`dot dot-${tone}`} aria-hidden="true" />
      <span>{children}</span>
    </span>
  )
}

/** Status as dot + text: muted green active, grey closed, amber unknown.
 *  Uses the seed's status label when there is one. */
export function StatusDot({ label, state }: { label: string | null; state: ActiveState }) {
  const s = STATE[state]
  const text = label ?? s.text
  // A label like "Authorised" on a firm whose status is unknown would hide
  // that; say it.
  const suffix = state === 'unknown' && label && !/unknown/i.test(label) ? ' (status unknown)' : ''
  return (
    <Dot tone={s.tone} title={s.title}>
      {text}
      {suffix && <span className="muted">{suffix}</span>}
    </Dot>
  )
}
