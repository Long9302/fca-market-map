import { type ReactNode, useId } from 'react'

/** A small muted heading over label/value rows. */
export function Section({ title, children }: { title: ReactNode; children: ReactNode }) {
  const id = useId()
  return (
    <section className="sheet-section" aria-labelledby={id}>
      <h2 id={id} className="sheet-heading">
        {title}
      </h2>
      {children}
    </section>
  )
}

/** Label/value rows separated by thin dividers. */
export function Rows({ children }: { children: ReactNode }) {
  return <dl className="sheet-rows">{children}</dl>
}

/** One label/value row. Every row is shown: pass a fallback (NotKnown,
 *  NotCollected) rather than leaving the value empty. */
export function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="sheet-row">
      <dt>{label}</dt>
      <dd>{children}</dd>
    </div>
  )
}

/** A seed value the seed doesn't have. */
export function NotKnown() {
  return <span className="muted">Not known</span>
}

/** A value that will come from the FCA Register once collection runs. */
export function NotCollected() {
  return <span className="muted">From the FCA Register, not yet collected</span>
}

/** The value, or "Not known" when it is null, undefined or blank. */
export function Known({ children }: { children?: ReactNode }) {
  if (children === null || children === undefined || (typeof children === 'string' && !children.trim())) return <NotKnown />
  return <>{children}</>
}
