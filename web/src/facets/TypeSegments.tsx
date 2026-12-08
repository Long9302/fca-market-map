import { useId } from 'react'
import { Count } from './Count'

interface Props {
  options: string[]
  counts: Record<string, number> | undefined
  selected: string[]
  onChange: (selected: string[]) => void
}

/** The display order; any other type in the data follows. */
const ORDER = ['Network', 'Appointed Representative', 'Directly authorised']

/** Firm type as segmented radio buttons: All or one type. */
export function TypeSegments({ options, counts, selected, onChange }: Props) {
  const name = useId()
  const types = [...ORDER.filter((t) => options.includes(t)), ...options.filter((t) => !ORDER.includes(t))]
  // A shared link with several types selects no single segment.
  const current = selected.length === 0 ? '' : selected.length === 1 ? selected[0] : null
  const all = counts && Object.values(counts).reduce((a, b) => a + b, 0)
  const segments = [{ value: '', label: 'All', n: all }, ...types.map((t) => ({ value: t, label: t, n: counts ? (counts[t] ?? 0) : undefined }))]

  return (
    <fieldset className="facet">
      <legend className="facet-title">Type</legend>
      <div className="segments">
        {segments.map((s) => (
          <label key={s.value} className="segment">
            <input
              type="radio"
              name={name}
              value={s.value}
              checked={current === s.value}
              onChange={() => onChange(s.value ? [s.value] : [])}
            />
            <span className="segment-face">
              <span>{s.label}</span>
              <Count n={s.n} />
            </span>
          </label>
        ))}
      </div>
    </fieldset>
  )
}
