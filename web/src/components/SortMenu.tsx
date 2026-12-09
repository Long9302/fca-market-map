import { useId } from 'react'
import { effectiveSort } from '../filters'

/** Why the adviser sorts are off on a database with no adviser counts. */
export const ADVISERS_LATER = 'Available once FCA Register data is loaded'

/** Labels for sorts set from the column headers, shown while one is in use. */
const OTHER: Record<string, string> = {
  '-name': 'Name Z–A',
  town: 'Location A–Z',
  '-town': 'Location Z–A',
  network: 'Network A–Z',
  '-network': 'Network Z–A',
}

interface Props {
  q: string
  /** The URL's sort; null is relevance (name A–Z when not searching). */
  sort: string | null
  hasAdvisers: boolean
  onSort: (sort: string | null) => void
}

/** "Sort by": Relevance (the default when searching), Name A–Z, and
 *  Advisers high to low / low to high (disabled without adviser data). */
export function SortMenu({ q, sort, hasAdvisers, onSort }: Props) {
  const id = useId()
  const current = effectiveSort(q, sort)
  const searching = Boolean(q.trim())
  return (
    <span className="sort-menu">
      <label htmlFor={id} className="muted small">
        Sort by
      </label>
      <select
        id={id}
        className="select"
        title={hasAdvisers ? undefined : `Adviser sorts: ${ADVISERS_LATER.toLowerCase()}`}
        value={current} onChange={(e) => onSort(e.target.value === 'relevance' ? null : e.target.value)}>
        <option value="relevance" disabled={!searching} title={searching ? undefined : 'Applies when searching'}>
          Relevance
        </option>
        <option value="name">Name A–Z</option>
        {OTHER[current] && <option value={current}>{OTHER[current]}</option>}
        <option value="advisers_desc" disabled={!hasAdvisers} title={hasAdvisers ? undefined : ADVISERS_LATER}>
          Advisers: high to low
        </option>
        <option value="advisers_asc" disabled={!hasAdvisers} title={hasAdvisers ? undefined : ADVISERS_LATER}>
          Advisers: low to high
        </option>
      </select>
    </span>
  )
}
