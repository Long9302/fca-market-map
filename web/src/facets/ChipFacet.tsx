import { useId } from 'react'
import { serviceLabel, visibleServices } from '../text'
import { Count } from './Count'

interface Props {
  title: string
  options: string[]
  counts: Record<string, number> | undefined
  selected: string[]
  onChange: (selected: string[]) => void
}

/** Toggle chips (aria-pressed buttons) with live counts. */
export function ChipFacet({ title, options, counts, selected, onChange }: Props) {
  const titleId = useId()
  const toggle = (v: string) =>
    onChange(selected.includes(v) ? selected.filter((x) => x !== v) : [...selected, v])
  return (
    <div className="facet" role="group" aria-labelledby={titleId}>
      <div className="facet-title" id={titleId}>
        {title}
        {selected.length > 0 && (
          <button type="button" className="link-button" onClick={() => onChange([])} aria-label={`Clear ${title} filter`}>
            clear
          </button>
        )}
      </div>
      <div className="facet-chips">
        {visibleServices(options).map((o) => {
          const on = selected.includes(o)
          const n = counts ? (counts[o] ?? 0) : undefined
          return (
            <button
              key={o}
              type="button"
              className={on ? 'fchip fchip-on' : n === 0 ? 'fchip fchip-empty' : 'fchip'}
              aria-pressed={on}
              onClick={() => toggle(o)}
            >
              {serviceLabel(o)}
              <Count n={n} />
            </button>
          )
        })}
      </div>
    </div>
  )
}
