import type { ReactNode } from 'react'

/** A chart's caption: title, optional subtitle, optional controls on the right. */
export function ChartHead({ title, subtitle, controls }: { title: string; subtitle?: ReactNode; controls?: ReactNode }) {
  return (
    <figcaption className="chart-head">
      <span className="chart-titles">
        <span className="panel-title">{title}</span>
        {subtitle && <span className="chart-subtitle">{subtitle}</span>}
      </span>
      {controls}
    </figcaption>
  )
}
