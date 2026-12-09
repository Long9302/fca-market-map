import type { ReactNode } from 'react'

export function Section({ title, children, className }: {
  title: string
  children: ReactNode
  className?: string
}) {
  return (
    <section className={className ? `panel ${className}` : 'panel'}>
      <h2 className="panel-title">{title}</h2>
      {children}
    </section>
  )
}

/** A definition-list row; renders nothing when value is empty. */
export function Row({ label, children }: { label: string; children: ReactNode }) {
  if (children === null || children === undefined || children === '') return null
  return (
    <>
      <dt>{label}</dt>
      <dd>{children}</dd>
    </>
  )
}

/** Shown where a value is missing, so the row doesn't look broken. */
export function NotAvailable() {
  return <span className="muted">Not available</span>
}
