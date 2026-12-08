import { useId, useState } from 'react'
import { Count } from './Count'

export interface CheckOption {
  value: string
  label: string
  /** Extra text, e.g. an FRN to tell apart networks of the same name. */
  detail?: string
}

interface Props {
  options: CheckOption[]
  counts: Record<string, number> | undefined
  selected: string[]
  onChange: (selected: string[]) => void
  /** Show this many (largest first) until "Show all"; selected ones always show. */
  top?: number
  /** Accessible name of the list, when it has no legend of its own. */
  label?: string
}

/** Checkboxes with live counts, largest first. */
export function CheckList({ options, counts, selected, onChange, top, label }: Props) {
  const [expanded, setExpanded] = useState(false)
  const listId = useId()
  const count = (v: string) => (counts ? (counts[v] ?? 0) : undefined)
  const sorted = counts
    ? [...options].sort((a, b) => (count(b.value)! - count(a.value)!) || a.label.localeCompare(b.label))
    : options
  const limited = top !== undefined && !expanded && sorted.length > top
  const shown = limited
    ? sorted.filter((o, i) => i < top || selected.includes(o.value))
    : sorted
  const hidden = sorted.length - shown.length
  const toggle = (v: string) =>
    onChange(selected.includes(v) ? selected.filter((x) => x !== v) : [...selected, v])

  return (
    <>
      <ul id={listId} className="checklist" aria-label={label}>
        {shown.map((o) => {
          const n = count(o.value)
          return (
            <li key={o.value}>
              <label className={n === 0 && !selected.includes(o.value) ? 'check check-empty' : 'check'}>
                <input type="checkbox" checked={selected.includes(o.value)} onChange={() => toggle(o.value)} />
                <span className="check-label">
                  {o.label}
                  {o.detail && <span className="check-detail"> {o.detail}</span>}
                </span>
                <Count n={n} />
              </label>
            </li>
          )
        })}
      </ul>
      {top !== undefined && sorted.length > top && (
        <button
          type="button"
          className="link-button show-all"
          aria-expanded={expanded}
          aria-controls={listId}
          onClick={() => setExpanded((e) => !e)}
        >
          {expanded ? 'Show fewer' : `Show all (${hidden} more)`}
        </button>
      )}
    </>
  )
}
